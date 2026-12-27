//! The parser: tokens to a [`Module`] (`tobjc/language.md`).
//!
//! Statements and expressions are C's, with messages, labeled arguments and
//! the keywords of §5. A statement that begins with a type is a declaration:
//! a type is a keyword of a type, a class name, or an identifier followed by
//! a name (`size_t n`) or by stars and a name (`FILE *f =`).

use crate::ast::{
    Arg, Catch, Class, Declarator, Expr, ExprKind, Extension, Field, Func, Import, Init, Item,
    Method, MethodKind, Module, Param, Part, Protocol, Ref, Sharing, Stmt, TryKind, Ty, VarDecl,
};
use crate::diag::{Diag, Pos};
use crate::lex::{Kind, Token};

type Result<T> = std::result::Result<T, Diag>;

/// Words that begin a type.
const TYPE_WORDS: &[&str] = &[
    "void",
    "char",
    "short",
    "int",
    "long",
    "signed",
    "unsigned",
    "float",
    "double",
    "__tfloat",
    "__tdouble",
    "const",
    "volatile",
    "_Bool",
    "__trit",
    "__tryte",
    "__tword",
    "trit",
    "tryte",
    "tword",
    "bool",
    "tribool",
    "id",
    "SEL",
    "Class",
    "struct",
    "enum",
];

/// Binary operators by precedence, lowest first; assignment and `?:` are
/// handled apart.
const LEVELS: &[&[&str]] = &[
    &["||", "|||"],
    &["&&", "&&&"],
    &["|"],
    &["^"],
    &["&"],
    &["==", "!="],
    &["<", "<=", ">", ">="],
    &["<=>"],
    &["<<", ">>"],
    &["+", "-"],
    &["*", "/", "%"],
];

const ASSIGN: &[&str] = &[
    "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=",
];

/// Parses a module. `classes` are the class names known before parsing,
/// the Foundation's; the module's own are found by a first scan.
///
/// # Errors
///
/// Returns the first syntax error.
pub fn parse(tokens: Vec<Token>, classes: &[&str]) -> Result<Module> {
    parse_as(tokens, classes, false)
}

/// Parses an interface, `.toi` (ADR-0032): a module whose methods and
/// functions are declared with `;` in place of a body.
///
/// # Errors
///
/// Returns the first syntax error.
pub fn parse_interface(tokens: Vec<Token>, classes: &[&str]) -> Result<Module> {
    parse_as(tokens, classes, true)
}

/// The modules that `tokens` import, with where each `import` is, found
/// before parsing so that their classes are known to the parser.
#[must_use]
pub fn imports(tokens: &[Token]) -> Vec<(String, Pos)> {
    let mut out = Vec::new();
    for (i, w) in tokens.windows(2).enumerate() {
        let starts = i == 0 || matches!(tokens[i - 1].kind, Kind::Punct(";" | "}"));
        if starts
            && w[0].kind == Kind::Ident("import".into())
            && let Kind::Ident(name) = &w[1].kind
        {
            out.push((name.clone(), w[0].pos));
        }
    }
    out
}

fn parse_as(tokens: Vec<Token>, classes: &[&str], interface: bool) -> Result<Module> {
    let mut known: Vec<String> = classes.iter().map(|s| (*s).to_owned()).collect();
    for w in tokens.windows(2) {
        if ["class", "protocol", "actor"]
            .iter()
            .any(|&k| w[0].kind == Kind::Ident(k.into()))
            && let Kind::Ident(name) = &w[1].kind
            && name != "func"
        {
            known.push(name.clone());
        }
    }
    let mut p = Parser {
        toks: tokens,
        i: 0,
        classes: known,
        interface,
    };
    p.module()
}

/// Whether a method has a body.
#[derive(Clone, Copy)]
enum Body {
    /// In a class or an extension.
    Required,
    /// In a protocol.
    Forbidden,
}

/// Keywords that name values, never types.
fn is_value_word(s: &str) -> bool {
    matches!(
        s,
        "self" | "super" | "nil" | "true" | "false" | "unknown" | "sizeof"
    )
}

struct Parser {
    toks: Vec<Token>,
    i: usize,
    classes: Vec<String>,
    /// Whether this is an interface, whose methods have no bodies.
    interface: bool,
}

impl Parser {
    fn peek(&self) -> &Kind {
        &self.toks[self.i].kind
    }

    fn peek_at(&self, n: usize) -> &Kind {
        &self.toks[(self.i + n).min(self.toks.len() - 1)].kind
    }

    fn pos(&self) -> Pos {
        self.toks[self.i].pos
    }

    fn bump(&mut self) -> Token {
        let t = self.toks[self.i].clone();
        if self.i + 1 < self.toks.len() {
            self.i += 1;
        }
        t
    }

    fn is_punct(&self, p: &str) -> bool {
        matches!(self.peek(), Kind::Punct(q) if *q == p)
    }

    fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Kind::Ident(s) if s == w)
    }

    fn eat_punct(&mut self, p: &str) -> bool {
        if self.is_punct(p) {
            self.bump();
            true
        } else {
            false
        }
    }

    /// The `>` that closes type arguments or parameters; the first half of
    /// a `>>`, as in `TOArray<TOArray<TOString>>`.
    fn close_angle(&mut self) -> Result<()> {
        if self.is_punct(">>") {
            self.toks[self.i].kind = Kind::Punct(">");
            return Ok(());
        }
        self.expect_punct(">")
    }

    fn eat_word(&mut self, w: &str) -> bool {
        if self.is_word(w) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn error<T>(&self, what: &str) -> Result<T> {
        let found = match self.peek() {
            Kind::Ident(s) | Kind::Number(s) | Kind::Str(s) => format!("`{s}`"),
            Kind::CStr(s) => format!("`c{s}`"),
            Kind::Punct(p) => format!("`{p}`"),
            Kind::Eof => "the end of the file".to_owned(),
        };
        Err(Diag::new(
            self.pos(),
            format!("expected {what}, found {found}"),
        ))
    }

    fn expect_punct(&mut self, p: &str) -> Result<()> {
        if self.eat_punct(p) {
            Ok(())
        } else {
            self.error(&format!("`{p}`"))
        }
    }

    fn ident(&mut self) -> Result<String> {
        if let Kind::Ident(s) = self.peek() {
            let s = s.clone();
            self.bump();
            Ok(s)
        } else {
            self.error("a name")
        }
    }

    // ---- the top level ----

    fn module(&mut self) -> Result<Module> {
        let mut m = Module::default();
        if !self.eat_word("module") {
            return self.error("`module` and the module's name");
        }
        m.name = self.ident()?;
        self.expect_punct(";")?;
        while *self.peek() != Kind::Eof {
            if self.eat_word("cimport") {
                let Kind::Str(h) = self.peek().clone() else {
                    return self.error("a header name in quotes");
                };
                self.bump();
                self.expect_punct(";")?;
                m.cimports.push(h);
                continue;
            }
            if self.is_word("import") {
                let pos = self.pos();
                self.bump();
                let module = self.ident()?;
                let names = if self.eat_punct("{") {
                    let mut names = Vec::new();
                    loop {
                        names.push(self.ident()?);
                        if self.eat_punct("}") {
                            break;
                        }
                        self.expect_punct(",")?;
                    }
                    Some(names)
                } else {
                    None
                };
                self.expect_punct(";")?;
                m.imports.push(Import { module, names, pos });
                continue;
            }
            let (public, private) = self.visibility();
            let named = |k: &Kind| matches!(k, Kind::Ident(_));
            let sharing = if self.is_word("actor") && named(self.peek_at(1)) {
                Sharing::Actor
            } else if self.is_word("frozen")
                && matches!(self.peek_at(1), Kind::Ident(w) if w == "class")
            {
                self.bump();
                Sharing::Frozen
            } else {
                Sharing::None
            };
            if sharing == Sharing::Actor || self.is_word("class") {
                let mut c = self.class()?;
                c.sharing = sharing;
                c.public = public;
                m.items.push(Item::Class(c));
            } else if self.is_word("protocol") {
                let mut p = self.protocol()?;
                p.public = public;
                m.items.push(Item::Protocol(p));
            } else if self.is_word("extension") {
                let mut e = self.extension()?;
                e.public = public;
                m.items.push(Item::Extension(e));
            } else if self.is_word("func") {
                let pos = self.pos();
                self.bump();
                let name = self.ident()?;
                let (params, throws, ret) = self.signature()?;
                let (body, _) = self.method_body(Body::Required)?;
                m.items.push(Item::Func(Func {
                    name,
                    params,
                    ret,
                    throws,
                    body,
                    private,
                    public,
                    pos,
                }));
            } else if self.is_type_start() || self.is_reference_start() {
                let reference = self.reference();
                let mut d = self.var_decl()?;
                d.reference = reference;
                d.private = private;
                d.public = public;
                m.items.push(Item::Var(d));
            } else {
                return self.error("a class, a protocol, an extension, a function or a variable");
            }
        }
        Ok(m)
    }

    /// `public`, `internal` and `private`, in any order: whether the
    /// declaration is public, and whether it is private.
    fn visibility(&mut self) -> (bool, bool) {
        let (public, private, _) = self.visibility_written();
        (public, private)
    }

    /// As [`Self::visibility`], and whether any of the words was written.
    fn visibility_written(&mut self) -> (bool, bool, bool) {
        let (mut public, mut private, mut written) = (false, false, false);
        loop {
            if self.eat_word("public") {
                public = true;
                written = true;
            } else if self.eat_word("internal") {
                public = false;
                written = true;
            } else if self.eat_word("private") {
                written = true;
                private = true;
            } else {
                return (public, private, written);
            }
        }
    }

    /// The body of a method or function, as `need` says, and its source;
    /// in an interface, a body or `;`.
    fn method_body(&mut self, need: Body) -> Result<(Vec<Stmt>, String)> {
        let semicolon = match need {
            _ if self.interface => !self.is_punct("{"),
            Body::Required => false,
            Body::Forbidden => true,
        };
        if semicolon {
            self.expect_punct(";")?;
            return Ok((Vec::new(), String::new()));
        }
        let start = self.i;
        let body = self.block()?;
        let source: Vec<String> = self.toks[start..self.i]
            .iter()
            .map(|t| match &t.kind {
                Kind::Ident(s) | Kind::Number(s) | Kind::Str(s) => s.clone(),
                Kind::CStr(s) => format!("c{s}"),
                Kind::Punct(p) => (*p).to_owned(),
                Kind::Eof => String::new(),
            })
            .collect();
        Ok((body, source.join(" ")))
    }

    /// `: A, B` after a name, or nothing.
    fn names_after_colon(&mut self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        if self.eat_punct(":") {
            loop {
                names.push(self.ident()?);
                if !self.eat_punct(",") {
                    break;
                }
            }
        }
        Ok(names)
    }

    fn class(&mut self) -> Result<Class> {
        let pos = self.pos();
        self.bump();
        let name = self.ident()?;
        let mut params = Vec::new();
        if self.eat_punct("<") {
            loop {
                params.push(self.ident()?);
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.close_angle()?;
        }
        let mut protocols = self.names_after_colon()?;
        let superclass = (!protocols.is_empty()).then(|| protocols.remove(0));
        self.expect_punct("{")?;
        let mut c = Class {
            name,
            sharing: Sharing::None,
            params,
            superclass,
            protocols,
            fields: Vec::new(),
            methods: Vec::new(),
            public: false,
            pos,
        };
        while !self.eat_punct("}") {
            if *self.peek() == Kind::Eof {
                return self.error("`}`");
            }
            let (mut public, mut private, written) = self.visibility_written();
            let readonly = self.eat_word("readonly");
            if readonly {
                let (p, q) = self.visibility();
                public |= p;
                private |= q;
            }
            let reference = self.reference();
            if let Some(mut m) = self.method(public, Body::Required)? {
                // An initializer with no word of visibility is public, so a
                // public class can be created outside its module (ADR-0051).
                // In a class that is not public, the class itself hides it.
                if m.kind == MethodKind::Init && !written && !self.interface {
                    m.public = true;
                }
                c.methods.push(m);
            } else {
                let pos = self.pos();
                let ty = self.ty()?;
                let name = self.ident()?;
                self.expect_punct(";")?;
                c.fields.push(Field {
                    ty,
                    reference,
                    name,
                    readonly,
                    private,
                    public,
                    pos,
                });
            }
        }
        Ok(c)
    }

    /// `extension C { methods }` (§4.4).
    fn extension(&mut self) -> Result<Extension> {
        let pos = self.pos();
        self.bump();
        let class = self.ident()?;
        let protocols = self.names_after_colon()?;
        self.expect_punct("{")?;
        let mut e = Extension {
            class,
            protocols,
            methods: Vec::new(),
            public: false,
            pos,
        };
        while !self.eat_punct("}") {
            if *self.peek() == Kind::Eof {
                return self.error("`}`");
            }
            let (public, _) = self.visibility();
            match self.method(public, Body::Required)? {
                Some(m) => e.methods.push(m),
                None => {
                    return Err(Diag::new(
                        self.pos(),
                        "an extension adds methods only, not properties or fields",
                    ));
                }
            }
        }
        Ok(e)
    }

    /// `protocol P : Q { methods }` (§4.4).
    fn protocol(&mut self) -> Result<Protocol> {
        let pos = self.pos();
        self.bump();
        let name = self.ident()?;
        let parents = self.names_after_colon()?;
        self.expect_punct("{")?;
        let mut p = Protocol {
            name,
            parents,
            methods: Vec::new(),
            public: false,
            pos,
        };
        while !self.eat_punct("}") {
            if *self.peek() == Kind::Eof {
                return self.error("`}`");
            }
            let (public, _) = self.visibility();
            let optional = self.eat_word("optional");
            match self.method(public, Body::Forbidden)? {
                Some(mut m) => {
                    m.optional = optional;
                    p.methods.push(m);
                }
                None => return self.error("a method"),
            }
        }
        Ok(p)
    }

    /// A method or an initializer, or `None` if none starts here.
    fn method(&mut self, public: bool, need: Body) -> Result<Option<Method>> {
        let pos = self.pos();
        let (kind, base) = if self.eat_word("init") {
            (MethodKind::Init, "init".to_owned())
        } else if self.is_word("class") || self.is_word("func") {
            let kind = if self.eat_word("class") {
                MethodKind::Class
            } else {
                MethodKind::Instance
            };
            if !self.eat_word("func") {
                return self.error("`func`");
            }
            (kind, self.ident()?)
        } else {
            return Ok(None);
        };
        let (params, throws, ret) = self.signature()?;
        if kind == MethodKind::Init && ret.is_some() {
            return Err(Diag::new(pos, "an initializer has no result type"));
        }
        if kind == MethodKind::Init && throws {
            return Err(Diag::new(
                pos,
                "an initializer cannot throw yet (ADR-0037): throw from a `class func` that creates the object",
            ));
        }
        let (body, source) = self.method_body(need)?;
        Ok(Some(Method {
            kind,
            base,
            params,
            ret,
            throws,
            body,
            source,
            optional: false,
            public,
            pos,
        }))
    }

    /// `( params ) [throws] [-> T]`.
    fn signature(&mut self) -> Result<(Vec<Param>, bool, Option<Ty>)> {
        self.expect_punct("(")?;
        let mut params = Vec::new();
        if !self.eat_punct(")") {
            loop {
                let first = self.ident()?;
                let (label, name) = if let Kind::Ident(_) = self.peek() {
                    let name = self.ident()?;
                    ((first != "_").then_some(first), name)
                } else {
                    (Some(first.clone()), first)
                };
                self.expect_punct(":")?;
                let ty = self.ty()?;
                params.push(Param { label, name, ty });
                if self.eat_punct(")") {
                    break;
                }
                self.expect_punct(",")?;
            }
        }
        let throws = self.eat_word("throws");
        let ret = if self.eat_punct("->") {
            Some(self.ty()?)
        } else {
            None
        };
        Ok((params, throws, ret))
    }

    // ---- types and declarations ----

    fn is_class(&self, name: &str) -> bool {
        self.classes.iter().any(|c| c == name)
    }

    fn is_type_word_at(&self, n: usize) -> bool {
        match self.peek_at(n) {
            Kind::Ident(s) => TYPE_WORDS.contains(&s.as_str()) || self.is_class(s),
            _ => false,
        }
    }

    /// Whether a declaration starts here (see the module's comment).
    fn is_type_start(&self) -> bool {
        if self.is_function_type_start() || self.is_async_type_start() {
            return true;
        }
        // A class name followed by `.` or `(` is a receiver or a creation.
        if matches!(self.peek_at(1), Kind::Punct("." | "(")) {
            return false;
        }
        if self.is_type_word_at(0) {
            return true;
        }
        if !matches!(self.peek(), Kind::Ident(_)) {
            return false;
        }
        // `T? x =`, `T? x;`: an optional type.
        if matches!(self.peek_at(1), Kind::Punct("?"))
            && matches!(self.peek_at(2), Kind::Ident(_))
            && matches!(self.peek_at(3), Kind::Punct("=" | ";" | ","))
        {
            return true;
        }
        let mut n = 1;
        while matches!(self.peek_at(n), Kind::Punct("*")) {
            n += 1;
        }
        matches!(self.peek_at(n), Kind::Ident(_))
            && (n == 1 || matches!(self.peek_at(n + 1), Kind::Punct("=" | ";" | "," | "[")))
    }

    fn ty(&mut self) -> Result<Ty> {
        if self.is_punct("(") {
            return self.function_ty();
        }
        if self.is_async_type_start() {
            self.bump();
            let mut t = self.function_ty()?;
            if t.words != [crate::ast::FUNCTION_TYPE] {
                return Err(Diag::new(t.pos, "`async` precedes a function type here"));
            }
            t.words = vec![crate::ast::ASYNC_TYPE.to_owned()];
            return Ok(t);
        }
        let pos = self.pos();
        let mut words = Vec::new();
        loop {
            match self.peek().clone() {
                Kind::Ident(s) if s == "struct" || s == "enum" => {
                    self.bump();
                    words.push(s);
                    words.push(self.ident()?);
                }
                Kind::Ident(s) if TYPE_WORDS.contains(&s.as_str()) => {
                    self.bump();
                    words.push(s);
                }
                Kind::Ident(s) if words.iter().all(|w| w == "const" || w == "volatile") => {
                    self.bump();
                    words.push(s);
                }
                _ => break,
            }
        }
        if words.is_empty() {
            return self.error("a type");
        }
        // `TOArray<TOString>`: type arguments after a single name.
        let mut args = Vec::new();
        if words.len() == 1 && !TYPE_WORDS.contains(&words[0].as_str()) && self.eat_punct("<") {
            loop {
                args.push(self.ty()?);
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.close_angle()?;
        }
        let mut stars = 0;
        while self.eat_punct("*") {
            stars += 1;
            while self.eat_word("const") {}
        }
        let optional = self.eat_punct("?");
        Ok(Ty {
            words,
            args,
            stars,
            optional,
            pos,
        })
    }

    /// A function type, `(A, B) -> R`, or a parenthesized one made
    /// optional, `((A) -> R)?` (ADR-0052).
    fn function_ty(&mut self) -> Result<Ty> {
        let pos = self.pos();
        self.expect_punct("(")?;
        let mut args = Vec::new();
        if !self.eat_punct(")") {
            loop {
                args.push(self.ty()?);
                if self.eat_punct(")") {
                    break;
                }
                self.expect_punct(",")?;
            }
        }
        if self.eat_punct("->") {
            args.push(self.ty()?);
            return Ok(Ty {
                words: vec![crate::ast::FUNCTION_TYPE.to_owned()],
                args,
                stars: 0,
                optional: false,
                pos,
            });
        }
        match args.pop() {
            Some(mut t) if args.is_empty() && self.eat_punct("?") => {
                t.optional = true;
                Ok(t)
            }
            _ => self.error("`->` after the parameters of a function type"),
        }
    }

    /// The index of the token after the `)` that closes the `(` at `n`.
    fn after_parens(&self, n: usize) -> usize {
        let mut depth = 0usize;
        let mut k = n;
        loop {
            match self.peek_at(k) {
                Kind::Punct("(") => depth += 1,
                Kind::Punct(")") => {
                    depth -= 1;
                    if depth == 0 {
                        return k + 1;
                    }
                }
                Kind::Eof => return k,
                _ => {}
            }
            k += 1;
        }
    }

    /// Whether a function type starts here: `(…) ->`, or `((…) -> R)? x`.
    fn is_function_type_start(&self) -> bool {
        if !self.is_punct("(") {
            return false;
        }
        let k = self.after_parens(0);
        matches!(self.peek_at(k), Kind::Punct("->"))
            || (matches!(self.peek_at(k), Kind::Punct("?"))
                && matches!(self.peek_at(k + 1), Kind::Ident(_))
                && matches!(self.peek_at(k + 2), Kind::Punct("=" | ";" | ",")))
    }

    /// Whether `async (…) -> R` starts here (ADR-0115).
    fn is_async_type_start(&self) -> bool {
        self.is_word("async") && matches!(self.peek_at(1), Kind::Punct("("))
    }

    /// `async T x = e;` (ADR-0115).
    fn async_decl(&mut self) -> Result<Stmt> {
        self.bump();
        let ty = self.ty()?;
        let pos = self.pos();
        let name = self.ident()?;
        self.expect_punct("=")?;
        let e = self.expr()?;
        self.expect_punct(";")?;
        let throws = matches!(e.kind, ExprKind::Try(crate::ast::TryKind::Plain, _));
        let void = ty.words == ["void"] && ty.stars == 0;
        let at = e.pos;
        let body = if void {
            Stmt::Expr(e)
        } else {
            Stmt::Return(Some(e), at)
        };
        Ok(Stmt::Async {
            name,
            work: Box::new(crate::ast::Closure {
                params: Vec::new(),
                ret: (!void).then_some(ty),
                body: vec![body],
                weak: Vec::new(),
                apart: true,
                throws,
                pos: at,
            }),
            pos,
        })
    }

    /// Whether a closure starts here: `{ (…) ->`, `{ (…) in`, or `{ [`.
    fn is_closure_start(&self) -> bool {
        if !self.is_punct("{") {
            return false;
        }
        if matches!(self.peek_at(1), Kind::Punct("[")) {
            return true;
        }
        if !matches!(self.peek_at(1), Kind::Punct("(")) {
            return false;
        }
        let k = self.after_parens(1);
        matches!(self.peek_at(k), Kind::Punct("->"))
            || matches!(self.peek_at(k), Kind::Ident(w) if w == "in" || w == "throws")
    }

    /// `{ [weak x, …] (params) -> R in body }` (ADR-0052).
    fn closure(&mut self) -> Result<ExprKind> {
        let pos = self.pos();
        self.expect_punct("{")?;
        let mut weak = Vec::new();
        if self.eat_punct("[") {
            loop {
                if !self.eat_word("weak") {
                    return self.error("`weak` in a capture list");
                }
                weak.push(if self.eat_word("self") {
                    "self".to_owned()
                } else {
                    self.ident()?
                });
                if self.eat_punct("]") {
                    break;
                }
                self.expect_punct(",")?;
            }
        }
        let (params, throws, ret) = self.signature()?;
        if throws {
            return Err(Diag::new(pos, "a closure cannot throw yet (ADR-0052)"));
        }
        if !self.eat_word("in") {
            return self.error("`in` after the closure's parameters");
        }
        let mut body = Vec::new();
        while !self.eat_punct("}") {
            if *self.peek() == Kind::Eof {
                return self.error("`}`");
            }
            body.push(self.stmt()?);
        }
        Ok(ExprKind::Closure(Box::new(crate::ast::Closure {
            params,
            ret,
            body,
            weak,
            apart: false,
            throws: false,
            pos,
        })))
    }

    /// Whether a declaration starts here with `weak` or `unowned`.
    fn is_reference_start(&self) -> bool {
        matches!(self.peek(), Kind::Ident(w) if w == "weak" || w == "unowned")
            && matches!(self.peek_at(1), Kind::Ident(_))
    }

    /// `weak` or `unowned`, if one comes next (ADR-0034).
    fn reference(&mut self) -> Ref {
        if self.eat_word("weak") {
            Ref::Weak
        } else if self.eat_word("unowned") {
            Ref::Unowned
        } else {
            Ref::Strong
        }
    }

    fn var_decl(&mut self) -> Result<VarDecl> {
        let ty = self.ty()?;
        let mut vars = Vec::new();
        loop {
            let mut stars = 0;
            while self.eat_punct("*") {
                stars += 1;
            }
            let pos = self.pos();
            let name = self.ident()?;
            let mut dims = Vec::new();
            while self.eat_punct("[") {
                if self.eat_punct("]") {
                    dims.push(None);
                } else {
                    dims.push(Some(self.expr()?));
                    self.expect_punct("]")?;
                }
            }
            let init = if self.eat_punct("=") {
                Some(self.init()?)
            } else {
                None
            };
            vars.push(Declarator {
                stars,
                name,
                dims,
                init,
                pos,
            });
            if self.eat_punct(";") {
                break;
            }
            self.expect_punct(",")?;
        }
        Ok(VarDecl {
            ty,
            reference: Ref::Strong,
            vars,
            private: false,
            public: false,
        })
    }

    fn init(&mut self) -> Result<Init> {
        if !self.is_closure_start() && self.eat_punct("{") {
            let mut list = Vec::new();
            while !self.eat_punct("}") {
                list.push(self.init()?);
                if !self.eat_punct(",") {
                    self.expect_punct("}")?;
                    break;
                }
            }
            Ok(Init::List(list))
        } else {
            Ok(Init::Expr(self.assign()?))
        }
    }

    // ---- statements ----

    fn block(&mut self) -> Result<Vec<Stmt>> {
        self.expect_punct("{")?;
        let mut out = Vec::new();
        while !self.eat_punct("}") {
            if *self.peek() == Kind::Eof {
                return self.error("`}`");
            }
            out.push(self.stmt()?);
        }
        Ok(out)
    }

    /// The body of `if` or `while`: a block, or any statement after a
    /// condition in parentheses.
    /// The cases of `branch`, after its value: `{ case v: statements … }`.
    fn branch(&mut self, e: Expr, pos: Pos) -> Result<Stmt> {
        self.expect_punct("{")?;
        let mut cases = Vec::new();
        while !self.eat_punct("}") {
            if !self.eat_word("case") {
                return self.error("`case`");
            }
            let v = self.expr()?;
            self.expect_punct(":")?;
            let mut body = Vec::new();
            while !self.is_punct("}") && !matches!(self.peek(), Kind::Ident(w) if w == "case") {
                if *self.peek() == Kind::Eof {
                    return self.error("`}`");
                }
                body.push(self.stmt()?);
            }
            cases.push((v, body));
        }
        Ok(Stmt::Branch(e, cases, pos))
    }

    /// The clauses of `do`/`catch`, after the body of `do` (ADR-0037).
    fn catches(&mut self, body: Vec<Stmt>, pos: Pos) -> Result<Stmt> {
        let mut clauses = Vec::new();
        while self.is_word("catch") {
            let at = self.pos();
            self.bump();
            let (mut name, mut class) = (None, None);
            if self.eat_word("let") {
                name = Some(self.ident()?);
                if self.eat_word("as") {
                    class = Some(self.ident()?);
                }
            }
            let body = self.block()?;
            clauses.push(Catch {
                name,
                class,
                body,
                pos: at,
            });
        }
        Ok(Stmt::DoCatch(body, clauses, pos))
    }

    fn body(&mut self) -> Result<Box<Stmt>> {
        if self.is_punct("{") {
            Ok(Box::new(Stmt::Block(self.block()?)))
        } else {
            Ok(Box::new(self.stmt()?))
        }
    }

    #[expect(clippy::too_many_lines, reason = "one branch per kind of statement")]
    fn stmt(&mut self) -> Result<Stmt> {
        let pos = self.pos();
        if self.is_punct("{") {
            return Ok(Stmt::Block(self.block()?));
        }
        if self.eat_punct(";") {
            return Ok(Stmt::Empty);
        }
        if let Kind::Ident(w) = self.peek().clone() {
            match w.as_str() {
                "if" => {
                    self.bump();
                    let cond = self.expr()?;
                    let then = self.body()?;
                    let els = if self.eat_word("else") {
                        Some(self.body()?)
                    } else {
                        None
                    };
                    return Ok(Stmt::If(cond, then, els));
                }
                "while" => {
                    self.bump();
                    let cond = self.expr()?;
                    return Ok(Stmt::While(cond, self.body()?));
                }
                "do" => {
                    self.bump();
                    let body = self.body()?;
                    if self.is_word("catch") {
                        let Stmt::Block(body) = *body else {
                            return self.error("`while`");
                        };
                        return self.catches(body, pos);
                    }
                    if !self.eat_word("while") {
                        return self.error("`while` or `catch`");
                    }
                    let cond = self.expr()?;
                    self.expect_punct(";")?;
                    return Ok(Stmt::Do(body, cond));
                }
                "for" => {
                    self.bump();
                    self.expect_punct("(")?;
                    let init = if self.eat_punct(";") {
                        None
                    } else if self.is_type_start() {
                        Some(Box::new(Stmt::Decl(self.var_decl()?)))
                    } else {
                        let e = self.expr()?;
                        self.expect_punct(";")?;
                        Some(Box::new(Stmt::Expr(e)))
                    };
                    let cond = if self.is_punct(";") {
                        None
                    } else {
                        Some(self.expr()?)
                    };
                    self.expect_punct(";")?;
                    let step = if self.is_punct(")") {
                        None
                    } else {
                        Some(self.expr()?)
                    };
                    self.expect_punct(")")?;
                    return Ok(Stmt::For(init, cond, step, self.body()?));
                }
                "branch" => {
                    self.bump();
                    let e = self.expr()?;
                    return self.branch(e, pos);
                }
                "switch" => {
                    self.bump();
                    let e = self.expr()?;
                    return Ok(Stmt::Switch(e, self.body()?));
                }
                "case" => {
                    self.bump();
                    let e = self.expr()?;
                    self.expect_punct(":")?;
                    return Ok(Stmt::Case(e));
                }
                "default" => {
                    self.bump();
                    self.expect_punct(":")?;
                    return Ok(Stmt::Default);
                }
                "break" => {
                    self.bump();
                    self.expect_punct(";")?;
                    return Ok(Stmt::Break);
                }
                "continue" => {
                    self.bump();
                    self.expect_punct(";")?;
                    return Ok(Stmt::Continue);
                }
                "return" => {
                    self.bump();
                    let e = if self.is_punct(";") {
                        None
                    } else {
                        Some(self.expr()?)
                    };
                    self.expect_punct(";")?;
                    return Ok(Stmt::Return(e, pos));
                }
                "goto" => {
                    self.bump();
                    let l = self.ident()?;
                    self.expect_punct(";")?;
                    return Ok(Stmt::Goto(l));
                }
                "throw" => {
                    self.bump();
                    let e = self.expr()?;
                    self.expect_punct(";")?;
                    return Ok(Stmt::Throw(e, pos));
                }
                "async" if matches!(self.peek_at(1), Kind::Ident(_)) => {
                    return self.async_decl();
                }
                "defer" if matches!(self.peek_at(1), Kind::Punct("{")) => {
                    self.bump();
                    return Ok(Stmt::Defer(self.block()?, pos));
                }
                "guard" if matches!(self.peek_at(1), Kind::Ident(s) if s == "let") => {
                    self.bump();
                    self.bump();
                    let name = self.ident()?;
                    self.expect_punct("=")?;
                    let e = self.expr()?;
                    if !self.eat_word("else") {
                        return self.error("`else`");
                    }
                    let body = self.block()?;
                    return Ok(Stmt::Guard(name, e, body, pos));
                }
                _ => {}
            }
            if matches!(self.peek_at(1), Kind::Punct(":")) {
                self.bump();
                self.bump();
                return Ok(Stmt::Label(w, Box::new(self.stmt()?)));
            }
        }
        // `try f(x);` is not a declaration of `f` of type `try`, nor `await x;`.
        let marked = self.is_word("try") || self.is_word("await");
        if !marked && self.is_reference_start() {
            let reference = self.reference();
            let mut d = self.var_decl()?;
            d.reference = reference;
            return Ok(Stmt::Decl(d));
        }
        if !marked && self.is_type_start() {
            return Ok(Stmt::Decl(self.var_decl()?));
        }
        let e = self.expr()?;
        self.expect_punct(";")?;
        Ok(Stmt::Expr(e))
    }

    // ---- expressions ----

    fn expr(&mut self) -> Result<Expr> {
        self.assign()
    }

    fn assign(&mut self) -> Result<Expr> {
        // `try` covers everything to its right (ADR-0037).
        if self.is_word("try") {
            let pos = self.pos();
            self.bump();
            let kind = if self.eat_punct("?") {
                TryKind::Optional
            } else if self.eat_punct("!") {
                TryKind::Force
            } else {
                TryKind::Plain
            };
            let e = self.assign()?;
            return Ok(Expr {
                kind: ExprKind::Try(kind, Box::new(e)),
                pos,
            });
        }
        let lhs = self.cond()?;
        if let Kind::Punct(p) = *self.peek()
            && ASSIGN.contains(&p)
        {
            self.bump();
            let rhs = self.assign()?;
            let pos = lhs.pos;
            return Ok(Expr {
                kind: ExprKind::Binary(p, Box::new(lhs), Box::new(rhs)),
                pos,
            });
        }
        Ok(lhs)
    }

    /// `a ?? b`, which groups to the right and binds less than `||`.
    fn coalesce(&mut self) -> Result<Expr> {
        let a = self.binary(0)?;
        if self.eat_punct("??") {
            let b = self.coalesce()?;
            let pos = a.pos;
            return Ok(Expr {
                kind: ExprKind::Coalesce(Box::new(a), Box::new(b)),
                pos,
            });
        }
        Ok(a)
    }

    fn cond(&mut self) -> Result<Expr> {
        let c = self.coalesce()?;
        if self.eat_punct("?") {
            let a = self.expr()?;
            self.expect_punct(":")?;
            let b = self.cond()?;
            let pos = c.pos;
            return Ok(Expr {
                kind: ExprKind::Cond(Box::new(c), Box::new(a), Box::new(b)),
                pos,
            });
        }
        Ok(c)
    }

    fn binary(&mut self, level: usize) -> Result<Expr> {
        if level == LEVELS.len() {
            return self.unary();
        }
        let mut lhs = self.binary(level + 1)?;
        while let Kind::Punct(p) = *self.peek() {
            if !LEVELS[level].contains(&p) {
                break;
            }
            self.bump();
            let rhs = self.binary(level + 1)?;
            let pos = lhs.pos;
            lhs = Expr {
                kind: ExprKind::Binary(p, Box::new(lhs), Box::new(rhs)),
                pos,
            };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<Expr> {
        // A `try` inside an expression is read, so that the lowering can
        // say where it belongs.
        if self.is_word("try") {
            return self.assign();
        }
        let pos = self.pos();
        if self.is_word("await") && matches!(self.peek_at(1), Kind::Ident(_) | Kind::Punct("(")) {
            self.bump();
            let e = self.unary()?;
            return Ok(Expr {
                kind: ExprKind::Await(Box::new(e)),
                pos,
            });
        }
        if let Kind::Punct(p) = *self.peek()
            && ["-", "+", "!", "~", "~~~", "*", "&", "++", "--"].contains(&p)
        {
            self.bump();
            let e = self.unary()?;
            return Ok(Expr {
                kind: ExprKind::Unary(p, Box::new(e)),
                pos,
            });
        }
        if self.eat_word("sizeof") {
            if self.is_punct("(") && self.type_in_parens() {
                self.bump();
                let ty = self.ty()?;
                self.expect_punct(")")?;
                return Ok(Expr {
                    kind: ExprKind::SizeofTy(ty),
                    pos,
                });
            }
            let e = self.unary()?;
            return Ok(Expr {
                kind: ExprKind::SizeofExpr(Box::new(e)),
                pos,
            });
        }
        if self.is_punct("(") && self.is_cast() {
            self.bump();
            let ty = self.ty()?;
            self.expect_punct(")")?;
            let e = self.unary()?;
            return Ok(Expr {
                kind: ExprKind::Cast(ty, Box::new(e)),
                pos,
            });
        }
        self.postfix()
    }

    /// After `(`: a type keyword, a class name, or an identifier with stars
    /// before the `)`.
    fn type_in_parens(&self) -> bool {
        // `(C.m() …)` and `(C(…) …)` send to a class: not a cast.
        if let Kind::Ident(w) = self.peek_at(1)
            && self.is_class(w)
            && matches!(self.peek_at(2), Kind::Punct("." | "("))
        {
            return false;
        }
        if self.is_type_word_at(1) {
            return true;
        }
        if !matches!(self.peek_at(1), Kind::Ident(_)) {
            return false;
        }
        let mut n = 2;
        while matches!(self.peek_at(n), Kind::Punct("*")) {
            n += 1;
        }
        n > 2 && matches!(self.peek_at(n), Kind::Punct(")"))
    }

    /// Whether `(` starts a cast: a type in parentheses, or `(name)`
    /// followed by the start of an operand (§5.1).
    fn is_cast(&self) -> bool {
        if self.type_in_parens() {
            return true;
        }
        matches!(self.peek_at(1), Kind::Ident(s) if !is_value_word(s))
            && matches!(self.peek_at(2), Kind::Punct(")"))
            && matches!(
                self.peek_at(3),
                Kind::Ident(_)
                    | Kind::Number(_)
                    | Kind::Str(_)
                    | Kind::CStr(_)
                    | Kind::Punct("(" | "!" | "~")
            )
    }

    fn postfix(&mut self) -> Result<Expr> {
        let mut e = self.primary()?;
        loop {
            let pos = e.pos;
            if self.eat_punct("(") {
                let mut args = Vec::new();
                if !self.eat_punct(")") {
                    loop {
                        let label = if matches!(self.peek(), Kind::Ident(_))
                            && matches!(self.peek_at(1), Kind::Punct(":"))
                        {
                            let l = self.ident()?;
                            self.bump();
                            Some(l)
                        } else {
                            None
                        };
                        let value = self.assign()?;
                        args.push(Arg { label, value });
                        if self.eat_punct(")") {
                            break;
                        }
                        self.expect_punct(",")?;
                    }
                }
                e = Expr {
                    kind: ExprKind::Call(Box::new(e), args),
                    pos,
                };
            } else if self.eat_punct("[") {
                let i = self.expr()?;
                self.expect_punct("]")?;
                e = Expr {
                    kind: ExprKind::Index(Box::new(e), Box::new(i)),
                    pos,
                };
            } else if self.eat_punct(".") {
                let name = self.ident()?;
                e = Expr {
                    kind: ExprKind::Dot(Box::new(e), name),
                    pos,
                };
            } else if self.eat_punct("->") {
                let name = self.ident()?;
                e = Expr {
                    kind: ExprKind::Arrow(Box::new(e), name),
                    pos,
                };
            } else if self.eat_punct("?.") {
                let name = self.ident()?;
                e = Expr {
                    kind: ExprKind::OptDot(Box::new(e), name),
                    pos,
                };
            } else if self.is_punct("++") || self.is_punct("--") {
                let Kind::Punct(p) = self.bump().kind else {
                    unreachable!()
                };
                e = Expr {
                    kind: ExprKind::Postfix(p, Box::new(e)),
                    pos,
                };
            } else {
                return Ok(e);
            }
        }
    }

    /// After `[`: an array or dictionary literal, or `None` for a message
    /// (ADR-0035). The first expression decides: `,` or `]` after it makes
    /// an array, `:` a dictionary; a name makes it a message's receiver.
    fn collection(&mut self) -> Result<Option<ExprKind>> {
        if self.eat_punct("]") {
            return Ok(Some(ExprKind::ArrayLit(Vec::new())));
        }
        if self.is_punct(":") && matches!(self.peek_at(1), Kind::Punct("]")) {
            self.bump();
            self.bump();
            return Ok(Some(ExprKind::DictLit(Vec::new())));
        }
        let start = self.i;
        let Ok(first) = self.assign() else {
            self.i = start;
            return Ok(None);
        };
        if self.is_punct(",") || self.is_punct("]") {
            let mut items = vec![first];
            while self.eat_punct(",") {
                if self.is_punct("]") {
                    break;
                }
                items.push(self.assign()?);
            }
            self.expect_punct("]")?;
            return Ok(Some(ExprKind::ArrayLit(items)));
        }
        if self.eat_punct(":") {
            let mut pairs = vec![(first, self.assign()?)];
            while self.eat_punct(",") {
                if self.is_punct("]") {
                    break;
                }
                let k = self.assign()?;
                self.expect_punct(":")?;
                pairs.push((k, self.assign()?));
            }
            self.expect_punct("]")?;
            return Ok(Some(ExprKind::DictLit(pairs)));
        }
        self.i = start;
        Ok(None)
    }

    /// The parts of a string literal that holds expressions, whose tokens
    /// are placed where they stand in the literal at `pos` (ADR-0038).
    fn interpolation(&self, pieces: &[crate::lex::Piece], pos: Pos) -> Result<ExprKind> {
        use crate::lex::Piece;
        let mut parts = Vec::new();
        for p in pieces {
            match p {
                Piece::Text(t) => parts.push(Part::Text(format!("\"{t}\""))),
                Piece::Expr(src, at) => {
                    let mut toks = crate::lex::tokens(src).map_err(|d| {
                        Diag::new(pos, format!("in an interpolated string: {}", d.message))
                    })?;
                    for t in &mut toks {
                        if t.pos.line == 1 {
                            t.pos.col += pos.col + u32::try_from(*at).unwrap_or(0) - 1;
                        }
                        t.pos.line += pos.line - 1;
                    }
                    let mut sub = Parser {
                        toks,
                        i: 0,
                        classes: self.classes.clone(),
                        interface: self.interface,
                    };
                    let e = sub.expr()?;
                    if *sub.peek() != Kind::Eof {
                        return sub.error("`)`");
                    }
                    parts.push(Part::Expr(e));
                }
            }
        }
        Ok(ExprKind::Interp(parts))
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each form")]
    fn primary(&mut self) -> Result<Expr> {
        let pos = self.pos();
        let kind = match self.peek().clone() {
            Kind::Number(s) => {
                self.bump();
                ExprKind::Number(s)
            }
            Kind::Str(s) => {
                self.bump();
                match crate::lex::pieces(&s) {
                    Some(pieces) => self.interpolation(&pieces, pos)?,
                    None => ExprKind::Str(s),
                }
            }
            Kind::CStr(s) => {
                self.bump();
                ExprKind::CStr(s)
            }
            Kind::Punct("(") => {
                self.bump();
                let e = self.expr()?;
                self.expect_punct(")")?;
                ExprKind::Paren(Box::new(e))
            }
            Kind::Punct("#") => {
                self.bump();
                if let Kind::Number(_) = self.peek() {
                    return Ok(Expr {
                        kind: ExprKind::Boxed(Box::new(self.primary()?)),
                        pos,
                    });
                }
                if self.eat_punct("(") {
                    let e = self.expr()?;
                    self.expect_punct(")")?;
                    return Ok(Expr {
                        kind: ExprKind::Boxed(Box::new(e)),
                        pos,
                    });
                }
                if !self.eat_word("selector") {
                    return self.error("a number, `(` or `selector` after `#`");
                }
                self.expect_punct("(")?;
                let base = self.ident()?;
                let mut labels = Vec::new();
                if self.eat_punct("(") {
                    while !self.eat_punct(")") {
                        let l = self.ident()?;
                        self.expect_punct(":")?;
                        labels.push((l != "_").then_some(l));
                    }
                }
                self.expect_punct(")")?;
                let labels: Vec<Option<&str>> = labels.iter().map(Option::as_deref).collect();
                ExprKind::Selector(crate::classes::selector(&base, &labels))
            }
            Kind::Punct("{") if self.is_closure_start() => self.closure()?,
            Kind::Ident(s) if s == "async" && matches!(self.peek_at(1), Kind::Punct("{")) => {
                self.bump();
                match self.closure()? {
                    ExprKind::Closure(mut c) => {
                        c.apart = true;
                        ExprKind::Closure(c)
                    }
                    other => other,
                }
            }
            Kind::Punct("[") => {
                self.bump();
                if let Some(kind) = self.collection()? {
                    return Ok(Expr { kind, pos });
                }
                let receiver = self.unary()?;
                let mut parts = Vec::new();
                loop {
                    // A part of a selector may have no keyword: `[a f: 1 : 2]`.
                    let word = if !parts.is_empty() && self.is_punct(":") {
                        String::new()
                    } else {
                        self.ident()?
                    };
                    if self.eat_punct(":") {
                        parts.push((word, Some(self.assign()?)));
                        if self.eat_punct("]") {
                            break;
                        }
                    } else if parts.is_empty() {
                        self.expect_punct("]")?;
                        parts.push((word, None));
                        break;
                    } else {
                        return self.error("`:`");
                    }
                }
                ExprKind::Message(Box::new(receiver), parts)
            }
            Kind::Ident(s) => {
                self.bump();
                match s.as_str() {
                    "nil" => ExprKind::Nil,
                    "true" => ExprKind::Bool(true),
                    "false" => ExprKind::Bool(false),
                    "unknown" => ExprKind::Unknown,
                    "self" => ExprKind::SelfRef,
                    "super" => ExprKind::Super,
                    _ => ExprKind::Ident(s),
                }
            }
            _ => return self.error("an expression"),
        };
        Ok(Expr { kind, pos })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lex::tokens;

    fn module(text: &str) -> Module {
        parse(tokens(text).unwrap(), &["TOObject", "TOString"]).unwrap()
    }

    #[test]
    fn a_class_has_fields_and_methods() {
        let m = module(
            "module Zoo;\n\
             class Dog : Animal { readonly long legs; private long n;\n\
               init(name: TOString) { super.init(); }\n\
               func move(to place: id, _ fast: bool) -> long { return 0; }\n\
               class func count() -> long { return 1; } }",
        );
        assert_eq!(m.name, "Zoo");
        let Item::Class(c) = &m.items[0] else {
            panic!()
        };
        assert_eq!(c.superclass.as_deref(), Some("Animal"));
        assert!(c.fields[0].readonly && c.fields[1].private);
        let mv = &c.methods[1];
        assert_eq!(mv.params[0].label.as_deref(), Some("to"));
        assert_eq!(mv.params[0].name, "place");
        assert_eq!(mv.params[1].label, None);
        assert_eq!(c.methods[2].kind, MethodKind::Class);
    }

    #[test]
    fn statements_tell_declarations_from_expressions() {
        let m = module(
            "module M; func f() { size_t n = 1; FILE *f = 0; a * b; x = y; Dog d = Dog(); \
             if n > 0 { n--; } while (n) n++; }",
        );
        let Item::Func(f) = &m.items[0] else { panic!() };
        assert!(matches!(f.body[0], Stmt::Decl(_)));
        assert!(matches!(f.body[1], Stmt::Decl(_)));
        assert!(matches!(f.body[2], Stmt::Decl(_)), "a * b; declares b");
        assert!(matches!(f.body[3], Stmt::Expr(_)));
        assert!(matches!(f.body[4], Stmt::Decl(_)), "a name and a name");
        assert!(matches!(f.body[5], Stmt::If(..)));
        assert!(matches!(f.body[6], Stmt::While(..)));
    }

    #[test]
    fn messages_have_two_spellings() {
        let m = module(
            "module M; func f() { [w resizeWithWidth: 8 height: h + 1]; [[A alloc] init]; w.resize(width: 8); }",
        );
        let Item::Func(f) = &m.items[0] else { panic!() };
        let Stmt::Expr(Expr {
            kind: ExprKind::Message(_, parts),
            ..
        }) = &f.body[0]
        else {
            panic!()
        };
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[1].0, "height");
        let Stmt::Expr(Expr {
            kind: ExprKind::Call(_, args),
            ..
        }) = &f.body[2]
        else {
            panic!()
        };
        assert_eq!(args[0].label.as_deref(), Some("width"));
    }

    #[test]
    fn casts_are_told_from_parentheses() {
        let m = module(
            "module M; func f() { x = (long)y; x = (FILE *)p; x = (n) - 1; x = (size_t)n; }",
        );
        let Item::Func(f) = &m.items[0] else { panic!() };
        let casts: Vec<bool> = f
            .body
            .iter()
            .map(|s| {
                let Stmt::Expr(Expr {
                    kind: ExprKind::Binary(_, _, rhs),
                    ..
                }) = s
                else {
                    panic!()
                };
                matches!(rhs.kind, ExprKind::Cast(..))
            })
            .collect();
        assert_eq!(casts, [true, true, false, true]);
    }
}
