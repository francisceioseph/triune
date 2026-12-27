//! Interfaces, `.toi` files (ADR-0032): what a module makes public, written
//! by `tobjc` when it compiles the module and read by the modules that
//! import it.
//!
//! An interface is text in the language itself, which the parser reads with
//! [`parse_interface`]: the module's `cimport` and `import` lines, then its
//! public classes, protocols, extensions, functions and variables, with
//! methods and functions declared without bodies. A public class lists only
//! its public properties: the runtime lays out a subclass in another module
//! after it, so its instance variables stay its own.

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::ast::{Item, Method, MethodKind, Module, Param, Sharing, Ty};
use crate::diag::Pos;
use crate::lex;
use crate::parse::{imports, parse_interface};

/// Reads the text of the interface `M.toi` of a module `M`.
pub type Loader<'a> = &'a dyn Fn(&str) -> Result<String, String>;

/// The interface of module `m`.
#[must_use]
#[expect(clippy::too_many_lines, reason = "one branch per kind of declaration")]
pub fn write(m: &Module) -> String {
    let mut out = format!("module {};\n", m.name);
    for h in &m.cimports {
        let _ = writeln!(out, "cimport {h};");
    }
    for i in &m.imports {
        match &i.names {
            None => {
                let _ = writeln!(out, "import {};", i.module);
            }
            Some(names) => {
                let _ = writeln!(out, "import {} {{ {} }};", i.module, names.join(", "));
            }
        }
    }
    let protocols: Vec<(&str, bool)> = m
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Protocol(p) => Some((p.name.as_str(), p.public)),
            _ => None,
        })
        .collect();
    let is_protocol = |name: &str| protocols.iter().find(|(n, _)| *n == name).map(|p| p.1);
    for item in &m.items {
        match item {
            Item::Class(c) if c.public => {
                let word = match c.sharing {
                    Sharing::None => "class",
                    Sharing::Frozen => "frozen class",
                    Sharing::Actor => "actor",
                };
                let _ = write!(out, "\npublic {word} {}", c.name);
                if !c.params.is_empty() {
                    let _ = write!(out, "<{}>", c.params.join(", "));
                }
                let names: Vec<&str> = c
                    .superclass
                    .iter()
                    .chain(&c.protocols)
                    .map(String::as_str)
                    .collect();
                if !names.is_empty() {
                    let _ = write!(out, " : {}", names.join(", "));
                }
                out.push_str(" {\n");
                for f in c.fields.iter().filter(|f| f.public && !f.private) {
                    let ro = if f.readonly { " readonly" } else { "" };
                    let _ = writeln!(
                        out,
                        "    public{ro} {}{} {};",
                        f.reference.keyword(),
                        ty(&f.ty),
                        f.name
                    );
                }
                methods(&mut out, &c.methods);
                out.push_str("}\n");
            }
            Item::Protocol(p) if p.public => {
                let _ = write!(out, "\npublic protocol {}", p.name);
                if !p.parents.is_empty() {
                    let _ = write!(out, " : {}", p.parents.join(", "));
                }
                out.push_str(" {\n");
                for m in &p.methods {
                    let optional = if m.optional { "optional " } else { "" };
                    let _ = writeln!(
                        out,
                        "    {optional}func {}({}){};",
                        m.base,
                        params(&m.params),
                        ret(m.throws, m.ret.as_ref())
                    );
                }
                out.push_str("}\n");
            }
            // The default methods of a protocol, with their bodies, which
            // the modules that adopt it compile again.
            Item::Extension(e) if is_protocol(&e.class) == Some(false) => {}
            Item::Extension(e) if is_protocol(&e.class) == Some(true) => {
                let _ = writeln!(out, "\npublic extension {} {{", e.class);
                for m in &e.methods {
                    let _ = writeln!(
                        out,
                        "    func {}({}){} {}",
                        m.base,
                        params(&m.params),
                        ret(m.throws, m.ret.as_ref()),
                        m.source
                    );
                }
                out.push_str("}\n");
            }
            Item::Extension(e) if e.public => {
                let _ = write!(out, "\npublic extension {}", e.class);
                if !e.protocols.is_empty() {
                    let _ = write!(out, " : {}", e.protocols.join(", "));
                }
                out.push_str(" {\n");
                methods(&mut out, &e.methods);
                out.push_str("}\n");
            }
            Item::Func(f) if f.public => {
                let _ = writeln!(
                    out,
                    "\npublic func {}({}){};",
                    f.name,
                    params(&f.params),
                    ret(f.throws, f.ret.as_ref())
                );
            }
            Item::Var(d) if d.public => {
                let names: Vec<String> = d
                    .vars
                    .iter()
                    .map(|v| {
                        format!(
                            "{}{}{}",
                            "*".repeat(v.stars),
                            v.name,
                            "[]".repeat(v.dims.len())
                        )
                    })
                    .collect();
                let _ = writeln!(out, "\npublic {} {};", ty(&d.ty), names.join(", "));
            }
            _ => {}
        }
    }
    out
}

/// The public methods of a class or an extension, without bodies.
fn methods(out: &mut String, list: &[Method]) {
    for m in list.iter().filter(|m| m.public) {
        let head = match m.kind {
            MethodKind::Init => "init".to_owned(),
            MethodKind::Instance => format!("func {}", m.base),
            MethodKind::Class => format!("class func {}", m.base),
        };
        let _ = writeln!(
            out,
            "    public {head}({}){};",
            params(&m.params),
            ret(m.throws, m.ret.as_ref())
        );
    }
}

fn ty(t: &Ty) -> String {
    let apart = t.words == [crate::ast::ASYNC_TYPE];
    if apart || t.words == [crate::ast::FUNCTION_TYPE] {
        let (ret, params) = t.args.split_last().expect("a result type");
        let params: Vec<String> = params.iter().map(ty).collect();
        let word = if apart { "async " } else { "" };
        let f = format!("{word}({}) -> {}", params.join(", "), ty(ret));
        return if t.optional { format!("({f})?") } else { f };
    }
    let mut s = t.words.join(" ");
    if !t.args.is_empty() {
        let args: Vec<String> = t.args.iter().map(ty).collect();
        s.push('<');
        s.push_str(&args.join(", "));
        s.push('>');
    }
    if t.stars > 0 {
        s.push(' ');
        s.push_str(&"*".repeat(t.stars));
    }
    if t.optional {
        s.push('?');
    }
    s
}

/// What follows the parameters: `throws`, and the result type.
fn ret(throws: bool, t: Option<&Ty>) -> String {
    let throws = if throws { " throws" } else { "" };
    format!(
        "{throws}{}",
        t.map_or_else(String::new, |t| format!(" -> {}", ty(t)))
    )
}

fn params(list: &[Param]) -> String {
    list.iter()
        .map(|p| match &p.label {
            None => format!("_ {}: {}", p.name, ty(&p.ty)),
            Some(l) if *l == p.name => format!("{}: {}", p.name, ty(&p.ty)),
            Some(l) => format!("{l} {}: {}", p.name, ty(&p.ty)),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Loads the interfaces that a module imports, and theirs, each once.
struct Loading<'a> {
    loader: Loader<'a>,
    /// The module being compiled, which no interface may import.
    root: String,
    /// The interfaces loaded, each after those it imports.
    done: Vec<Module>,
    /// The names of the modules being loaded, outermost first.
    stack: Vec<String>,
    /// Every class name known so far, the Foundation's first.
    classes: Vec<String>,
}

/// The interfaces that module `root`, whose source is `tokens`, imports,
/// directly or not, each after those it imports. `classes` are the class
/// names known before, the Foundation's.
///
/// # Errors
///
/// Returns a message for an interface that cannot be read or parsed, and
/// for a cycle of imports.
pub fn load(
    root: &str,
    file: &str,
    tokens: &[lex::Token],
    classes: &[&str],
    loader: Loader<'_>,
) -> Result<Vec<Module>, String> {
    let mut l = Loading {
        loader,
        root: root.to_owned(),
        done: Vec::new(),
        stack: vec![root.to_owned()],
        classes: classes.iter().map(|s| (*s).to_owned()).collect(),
    };
    for (name, pos) in imports(tokens) {
        l.module(&name, file, pos)?;
    }
    Ok(l.done)
}

impl Loading<'_> {
    /// Loads `name`, imported at `pos` of `from`.
    fn module(&mut self, name: &str, from: &str, pos: Pos) -> Result<(), String> {
        let at = |msg: String| format!("{from}:{}:{}: error: {msg}", pos.line, pos.col);
        if self.done.iter().any(|m| m.name == name) {
            return Ok(());
        }
        if name == self.root || self.stack.iter().any(|s| s == name) {
            let mut cycle = self.stack.clone();
            cycle.push(name.to_owned());
            return Err(at(format!(
                "modules import each other: {}",
                cycle.join(" → ")
            )));
        }
        let text = (self.loader)(name).map_err(|e| at(format!("cannot import `{name}`: {e}")))?;
        let file = format!("{name}.toi");
        let tokens = lex::tokens(&text).map_err(|d| d.render(&file, &text))?;
        self.stack.push(name.to_owned());
        for (dep, pos) in imports(&tokens) {
            self.module(&dep, &file, pos)?;
        }
        self.stack.pop();
        let known: Vec<&str> = self.classes.iter().map(String::as_str).collect();
        let m = parse_interface(tokens, &known).map_err(|d| d.render(&file, &text))?;
        if m.name != name {
            return Err(at(format!("`{file}` is the interface of `{}`", m.name)));
        }
        for item in &m.items {
            match item {
                Item::Class(c) => self.classes.push(c.name.clone()),
                Item::Protocol(p) => self.classes.push(p.name.clone()),
                _ => {}
            }
        }
        self.done.push(m);
        Ok(())
    }
}

/// The interface `text` of module `name`, read on its own, with the classes
/// `known` declared elsewhere.
///
/// # Errors
///
/// Returns the first error, rendered.
pub fn parse_text(name: &str, text: &str, known: &[String]) -> Result<Module, String> {
    let file = format!("{name}.toi");
    let tokens = lex::tokens(text).map_err(|d| d.render(&file, text))?;
    let known: Vec<&str> = known.iter().map(String::as_str).collect();
    parse_interface(tokens, &known).map_err(|d| d.render(&file, text))
}

/// An in-memory loader, from interface texts by module name; for tests and
/// for drivers that keep the interfaces they wrote.
pub fn from_map<S: std::hash::BuildHasher>(
    map: &HashMap<String, String, S>,
) -> impl Fn(&str) -> Result<String, String> + '_ {
    move |name| {
        map.get(name)
            .cloned()
            .ok_or_else(|| "no interface".to_owned())
    }
}
