//! Lowering: a checked [`Module`] to Tri-C (ADR-0031, `tobjc/language.md`).
//!
//! Every object is an `id` in the generated C, except `self` inside an
//! instance method, which points to the class's instance structure so that
//! instance variables are `self->…`. A message is a call of `to_msgSend`
//! cast to the method's type, found from the receiver's static type.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use crate::ast::{
    Arg, Class, Declarator, Expr, ExprKind, Func, Init, Item, Method, MethodKind, Module, Stmt,
    VarDecl,
};
use crate::classes::{ClassInfo, Classes, Ivar, ROOT, Sig, Type, capitalized, selector};
use crate::diag::{Diag, Pos};
use crate::lex::literal_len;
use crate::selector_symbol;

type Result<T> = std::result::Result<T, Diag>;

/// The generated C of a module.
#[derive(Clone, Debug)]
pub struct Output {
    /// The C text.
    pub c: String,
    /// Every selector the module sends or implements.
    pub selectors: BTreeSet<String>,
}

/// A value whose C type the compiler does not follow.
fn unknown() -> Type {
    Type::C(String::new())
}

/// The selector of a declared method.
fn method_selector(m: &Method) -> String {
    let labels: Vec<Option<&str>> = m.params.iter().map(|p| p.label.as_deref()).collect();
    selector(&m.base, &labels)
}

/// The C name of selector `sel` inside a symbol.
fn mangled(sel: &str) -> String {
    sel.replace(':', "_")
}

/// Lowers module `m`, read from `file`.
///
/// # Errors
///
/// Returns the first error.
pub fn lower(m: &Module, file: &str) -> Result<Output> {
    let mut classes = Classes::foundation();
    for item in &m.items {
        if let Item::Class(c) = item {
            let info = class_info(&classes, &m.name, c)?;
            classes.add(info);
        }
    }
    let mut globals: HashMap<String, Type> = HashMap::new();
    for item in &m.items {
        match item {
            Item::Var(d) => {
                let base = classes.resolve(&d.ty)?;
                for v in &d.vars {
                    globals.insert(v.name.clone(), declared_type(&base, v)?);
                }
            }
            Item::Func(f) => {
                let ret = f
                    .ret
                    .as_ref()
                    .map_or(Ok(Type::Void), |t| classes.resolve(t))?;
                globals.insert(f.name.clone(), ret);
            }
            Item::Class(_) => {}
        }
    }
    let mut g = Gen {
        module: m.name.clone(),
        file: file.to_owned(),
        classes,
        globals,
        selectors: BTreeSet::new(),
        strings: Vec::new(),
        f: FnCtx::default(),
    };
    g.module(m)
}

/// What the compiler knows of class `c` before lowering its methods.
fn class_info(classes: &Classes, module: &str, c: &Class) -> Result<ClassInfo> {
    if classes.get(&c.name).is_some() {
        return Err(Diag::new(
            c.pos,
            format!("class `{}` is declared twice", c.name),
        ));
    }
    let superclass = c.superclass.clone().unwrap_or_else(|| ROOT.to_owned());
    if classes.get(&superclass).is_none() {
        return Err(Diag::new(
            c.pos,
            format!(
                "unknown superclass `{superclass}`: a class must be declared before its subclasses"
            ),
        ));
    }
    let mut info = ClassInfo {
        name: c.name.clone(),
        module: module.to_owned(),
        superclass: Some(superclass.clone()),
        struct_name: format!("struct {module}_{}", c.name),
        methods: std::collections::BTreeMap::new(),
        class_methods: std::collections::BTreeMap::new(),
        ivars: Vec::new(),
    };
    for f in &c.fields {
        let ty = classes.resolve(&f.ty)?;
        if f.private {
            info.ivars.push(Ivar {
                name: f.name.clone(),
                ty,
            });
            continue;
        }
        info.ivars.push(Ivar {
            name: format!("_{}", f.name),
            ty: ty.clone(),
        });
        info.methods.insert(
            f.name.clone(),
            Sig {
                params: vec![],
                ret: ty.clone(),
            },
        );
        if !f.readonly {
            info.methods.insert(
                format!("set{}:", capitalized(&f.name)),
                Sig {
                    params: vec![ty],
                    ret: Type::Void,
                },
            );
        }
    }
    for m in &c.methods {
        let sel = method_selector(m);
        let mut params = Vec::new();
        for p in &m.params {
            params.push(classes.resolve(&p.ty)?);
        }
        let ret = match (&m.ret, m.kind) {
            (_, MethodKind::Init) => Type::Obj(Some(c.name.clone())),
            (Some(t), _) => classes.resolve(t)?,
            (None, _) => Type::Void,
        };
        if sel == "dealloc" && (m.kind != MethodKind::Instance || !params.is_empty()) {
            return Err(Diag::new(
                m.pos,
                "`dealloc` is an instance method without parameters",
            ));
        }
        let sig = Sig { params, ret };
        let (table, inherited) = if m.kind == MethodKind::Class {
            (
                &mut info.class_methods,
                classes.class_method(&superclass, &sel),
            )
        } else {
            (
                &mut info.methods,
                classes.instance_method(&superclass, &sel),
            )
        };
        if let Some(old) = inherited
            && !old.same_c(&sig)
            && m.kind != MethodKind::Init
        {
            return Err(Diag::new(
                m.pos,
                format!("`{sel}` overrides a method of another type"),
            ));
        }
        if table.insert(sel.clone(), sig).is_some() {
            return Err(Diag::new(
                m.pos,
                format!("`{sel}` is declared twice in `{}`", c.name),
            ));
        }
    }
    Ok(info)
}

/// The type of declarator `v` of a declaration of type `base`.
fn declared_type(base: &Type, v: &Declarator) -> Result<Type> {
    if v.stars == 0 && v.dims.is_empty() {
        return Ok(base.clone());
    }
    if base.is_object() {
        return Err(Diag::new(
            v.pos,
            "an object type is already a reference: write it without `*`",
        ));
    }
    Ok(unknown())
}

/// The method being lowered.
#[derive(Clone, Debug, Default)]
struct FnCtx {
    /// The class, for a method.
    class: Option<String>,
    /// What kind of method; `None` in a function.
    kind: Option<MethodKind>,
    /// Whether it is `dealloc`.
    dealloc: bool,
    /// Local variables and parameters, innermost scope last.
    scopes: Vec<HashMap<String, Type>>,
    /// Whether it sends to `super`.
    uses_super: bool,
}

struct Gen {
    module: String,
    file: String,
    classes: Classes,
    globals: HashMap<String, Type>,
    selectors: BTreeSet<String>,
    /// String literals as written, numbered by position.
    strings: Vec<String>,
    f: FnCtx,
}

impl Gen {
    fn module(&mut self, m: &Module) -> Result<Output> {
        let mut code = String::new();
        let mut protos = String::new();
        let mut globals = String::new();
        for item in &m.items {
            match item {
                Item::Var(d) => {
                    self.f = FnCtx::default();
                    let text = self.var_decl(d, "")?;
                    let storage = if d.private { "static " } else { "" };
                    let _ = writeln!(globals, "{storage}{text}");
                }
                Item::Func(f) => {
                    let (proto, body) = self.func(f)?;
                    let _ = writeln!(protos, "{proto};");
                    code.push_str(&body);
                }
                Item::Class(c) => code.push_str(&self.class(c)?),
            }
        }

        let mut out = format!(
            "/* Generated by tobjc from {}: module {} (ADR-0031). */\n#include <tobjc.h>\n",
            self.file, self.module
        );
        for h in &m.cimports {
            let _ = writeln!(out, "#include <{}>", &h[1..h.len() - 1]);
        }
        out.push('\n');
        for sel in &self.selectors {
            let _ = writeln!(out, "extern const char {}[];", selector_symbol(sel));
        }
        out.push('\n');
        let own: Vec<&ClassInfo> = m
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Class(c) => self.classes.get(&c.name),
                _ => None,
            })
            .collect();
        for c in &own {
            let _ = writeln!(
                out,
                "extern struct TOClass {}, {};",
                c.cls_symbol(),
                c.meta_symbol()
            );
        }
        for c in &own {
            let sup = self
                .classes
                .get(c.superclass.as_deref().unwrap_or(ROOT))
                .expect("checked");
            let _ = writeln!(
                out,
                "\n{} {{\n    {} super;",
                c.struct_name, sup.struct_name
            );
            for v in &c.ivars {
                let _ = writeln!(out, "    {} {};", v.ty.c(), v.name);
            }
            out.push_str("};\n");
        }
        out.push('\n');
        for (i, s) in self.strings.iter().enumerate() {
            let _ = writeln!(
                out,
                "static struct TOString TO_str_{}_{i} = {{{{&TO_cls_Foundation_TOString, -0t1}}, {}, {s}}};",
                self.module,
                literal_len(s)
            );
        }
        out.push_str(&protos);
        out.push_str(&globals);
        out.push_str(&code);
        Ok(Output {
            c: out,
            selectors: std::mem::take(&mut self.selectors),
        })
    }

    fn line(&self, pos: Pos) -> String {
        format!("/* {}:{} */\n", self.file, pos.line)
    }

    // ---- functions and classes ----

    fn params(&mut self, params: &[crate::ast::Param]) -> Result<Vec<String>> {
        let mut out = Vec::new();
        for p in params {
            let t = self.classes.resolve(&p.ty)?;
            out.push(format!("{} {}", t.c(), p.name));
            self.f
                .scopes
                .last_mut()
                .expect("a scope")
                .insert(p.name.clone(), t);
        }
        Ok(out)
    }

    fn func(&mut self, f: &Func) -> Result<(String, String)> {
        self.f = FnCtx {
            scopes: vec![HashMap::new()],
            ..FnCtx::default()
        };
        let ret = f
            .ret
            .as_ref()
            .map_or(Ok(Type::Void), |t| self.classes.resolve(t))?;
        let params = self.params(&f.params)?;
        let params = if params.is_empty() {
            "void".to_owned()
        } else {
            params.join(", ")
        };
        let storage = if f.private { "static " } else { "" };
        let proto = format!("{storage}{} {}({params})", ret.c(), f.name);
        let body = self.stmts(&f.body, 1)?;
        Ok((
            proto.clone(),
            format!("\n{}{proto} {{\n{body}}}\n", self.line(f.pos)),
        ))
    }

    #[expect(
        clippy::too_many_lines,
        reason = "accessors, methods and tables in order"
    )]
    fn class(&mut self, c: &Class) -> Result<String> {
        let info = self.classes.get(&c.name).expect("added").clone();
        let prefix = format!("{}_{}", self.module, c.name);
        let mut out = String::new();
        let mut table: Vec<(String, String)> = Vec::new();
        let mut ctable: Vec<(String, String)> = Vec::new();

        for f in c.fields.iter().filter(|f| !f.private) {
            let t = self.classes.resolve(&f.ty)?.c();
            let getter = format!("TO_imp_{prefix}_{}", mangled(&f.name));
            let _ = write!(
                out,
                "\n{}static {t} {getter}({} *self, SEL _cmd) {{\n    return self->_{};\n}}\n",
                self.line(f.pos),
                info.struct_name,
                f.name
            );
            table.push((f.name.clone(), getter));
            if !f.readonly {
                let sel = format!("set{}:", capitalized(&f.name));
                let setter = format!("TO_imp_{prefix}_{}", mangled(&sel));
                let _ = write!(
                    out,
                    "\nstatic void {setter}({} *self, SEL _cmd, {t} value) {{\n    self->_{} = value;\n}}\n",
                    info.struct_name, f.name
                );
                table.push((sel, setter));
            }
        }

        for m in &c.methods {
            let sel = method_selector(m);
            let class_method = m.kind == MethodKind::Class;
            let sig = if class_method {
                info.class_methods[&sel].clone()
            } else {
                info.methods[&sel].clone()
            };
            let name = format!(
                "TO_{}imp_{prefix}_{}",
                if class_method { "c" } else { "" },
                mangled(&sel)
            );
            self.f = FnCtx {
                class: Some(c.name.clone()),
                kind: Some(m.kind),
                dealloc: sel == "dealloc",
                scopes: vec![HashMap::new()],
                uses_super: false,
            };
            let receiver = if class_method {
                "Class self".to_owned()
            } else {
                format!("{} *self", info.struct_name)
            };
            let mut params = vec![receiver, "SEL _cmd".to_owned()];
            params.extend(self.params(&m.params)?);
            let ret = if m.kind == MethodKind::Init {
                "id".to_owned()
            } else {
                sig.ret.c()
            };
            let mut body = self.stmts(&m.body, 1)?;
            if m.kind == MethodKind::Init {
                body.push_str("    return (id)self;\n");
            }
            if self.f.dealloc {
                self.f.uses_super = true;
                let _ = write!(
                    body,
                    "TO_dealloc_end:\n    ((void (*)(struct TOSuper *, SEL))to_msgSendSuper)(to_super(&TO_super, (id)self, {}.superclass), {});\n",
                    info.cls_symbol(),
                    self.sel("dealloc")
                );
            }
            let head = if self.f.uses_super {
                "    struct TOSuper TO_super;\n"
            } else {
                ""
            };
            let _ = write!(
                out,
                "\n{}static {ret} {name}({}) {{\n{head}{body}}}\n",
                self.line(m.pos),
                params.join(", ")
            );
            self.sel(&sel);
            if class_method {
                ctable.push((sel, name));
            } else {
                table.push((sel, name));
            }
        }

        let sup = self
            .classes
            .get(info.superclass.as_deref().unwrap_or(ROOT))
            .expect("checked")
            .clone();
        let methods = self.method_table(&mut out, &format!("TO_methods_{prefix}"), &table);
        let cmethods = self.method_table(&mut out, &format!("TO_cmethods_{prefix}"), &ctable);
        let _ = write!(
            out,
            "\nstruct TOClass {} = {{\n    &TO_meta_Foundation_TOObject, -0t1, &{}, \"{}\",\n    sizeof(struct TOClass), {}, {cmethods}, NULL, NULL, 0,\n}};\n",
            info.meta_symbol(),
            sup.meta_symbol(),
            c.name,
            ctable.len()
        );
        let _ = write!(
            out,
            "\nstruct TOClass {} = {{\n    &{}, -0t1, &{}, \"{}\",\n    sizeof({}), {}, {methods}, NULL, NULL, 0,\n}};\n",
            info.cls_symbol(),
            info.meta_symbol(),
            sup.cls_symbol(),
            c.name,
            info.struct_name,
            table.len()
        );
        Ok(out)
    }

    /// Writes a table of methods; returns its name, or `NULL` if empty.
    fn method_table(&mut self, out: &mut String, name: &str, rows: &[(String, String)]) -> String {
        if rows.is_empty() {
            return "NULL".into();
        }
        let _ = writeln!(out, "\nstatic const struct TOMethod {name}[] = {{");
        for (sel, imp) in rows {
            let s = self.sel(sel);
            let _ = writeln!(out, "    {{{s}, (IMP){imp}}},");
        }
        out.push_str("};\n");
        name.to_owned()
    }

    /// Records selector `sel`; returns its symbol.
    fn sel(&mut self, sel: &str) -> String {
        self.selectors.insert(sel.to_owned());
        selector_symbol(sel)
    }

    // ---- statements ----

    fn stmts(&mut self, stmts: &[Stmt], depth: usize) -> Result<String> {
        self.f.scopes.push(HashMap::new());
        let mut out = String::new();
        for s in stmts {
            out.push_str(&self.stmt(s, depth)?);
        }
        self.f.scopes.pop();
        Ok(out)
    }

    fn stmt(&mut self, s: &Stmt, depth: usize) -> Result<String> {
        let ind = "    ".repeat(depth);
        Ok(match s {
            Stmt::Expr(e) => format!("{ind}{};\n", self.expr_stmt(e)?),
            Stmt::Decl(d) => format!("{ind}{}\n", self.var_decl(d, "")?),
            Stmt::If(c, t, e) => {
                let c = self.expr(c)?.0;
                let mut out = format!("{ind}if ({c})\n{}", self.sub(t, depth)?);
                if let Some(e) = e {
                    let _ = write!(out, "{ind}else\n{}", self.sub(e, depth)?);
                }
                out
            }
            Stmt::While(c, b) => {
                let c = self.expr(c)?.0;
                format!("{ind}while ({c})\n{}", self.sub(b, depth)?)
            }
            Stmt::Do(b, c) => {
                let body = self.sub(b, depth)?;
                format!("{ind}do\n{body}{ind}while ({});\n", self.expr(c)?.0)
            }
            Stmt::For(init, cond, step, body) => {
                self.f.scopes.push(HashMap::new());
                let init = match init.as_deref() {
                    None => String::new(),
                    Some(Stmt::Decl(d)) => {
                        let t = self.var_decl(d, "")?;
                        t[..t.len() - 1].to_owned()
                    }
                    Some(Stmt::Expr(e)) => self.expr_stmt(e)?,
                    Some(_) => unreachable!("the parser makes a declaration or an expression"),
                };
                let cond = cond.as_ref().map(|c| self.expr(c)).transpose()?;
                let step = step.as_ref().map(|c| self.expr_stmt(c)).transpose()?;
                let body = self.sub(body, depth)?;
                self.f.scopes.pop();
                format!(
                    "{ind}for ({init}; {}; {})\n{body}",
                    cond.map(|c| c.0).unwrap_or_default(),
                    step.unwrap_or_default()
                )
            }
            Stmt::Switch(e, b) => {
                let e = self.expr(e)?.0;
                format!("{ind}switch ({e})\n{}", self.sub(b, depth)?)
            }
            Stmt::Case(e) => format!("{ind}case {}:\n", self.expr(e)?.0),
            Stmt::Default => format!("{ind}default:\n"),
            Stmt::Break => format!("{ind}break;\n"),
            Stmt::Continue => format!("{ind}continue;\n"),
            Stmt::Goto(l) => format!("{ind}goto {l};\n"),
            Stmt::Label(l, s) => format!("{l}:\n{}", self.stmt(s, depth)?),
            Stmt::Block(_) => self.sub(s, depth)?,
            Stmt::Empty => format!("{ind};\n"),
            Stmt::Return(e, pos) => {
                let init = self.f.kind == Some(MethodKind::Init);
                match e {
                    _ if self.f.dealloc && e.is_none() => format!("{ind}goto TO_dealloc_end;\n"),
                    None if init => format!("{ind}return (id)self;\n"),
                    Some(_) if init || self.f.dealloc => {
                        return Err(Diag::new(*pos, "this method returns no value"));
                    }
                    None => format!("{ind}return;\n"),
                    Some(e) => format!("{ind}return {};\n", self.expr(e)?.0),
                }
            }
        })
    }

    /// A statement nested in another, as a block.
    fn sub(&mut self, s: &Stmt, depth: usize) -> Result<String> {
        let ind = "    ".repeat(depth);
        match s {
            Stmt::Block(b) => Ok(format!("{ind}{{\n{}{ind}}}\n", self.stmts(b, depth + 1)?)),
            s => {
                let inner = self.stmt(s, depth + 1)?;
                Ok(format!("{ind}{{\n{inner}{ind}}}\n"))
            }
        }
    }

    /// An expression used as a statement: a property assignment sends the
    /// setter here.
    fn expr_stmt(&mut self, e: &Expr) -> Result<String> {
        if let ExprKind::Binary("=", lhs, rhs) = &e.kind
            && let ExprKind::Dot(recv, name) = &lhs.kind
            && self.is_receiver(recv)?
        {
            let sel = format!("set{}:", capitalized(name));
            return Ok(self.send(recv, &sel, &[(**rhs).clone()], e.pos)?.0);
        }
        Ok(self.expr(e)?.0)
    }

    fn var_decl(&mut self, d: &VarDecl, ind: &str) -> Result<String> {
        let base = self.classes.resolve(&d.ty)?;
        let mut parts = Vec::new();
        for v in &d.vars {
            let t = declared_type(&base, v)?;
            let mut text = format!("{}{}", "*".repeat(v.stars), v.name);
            for dim in &v.dims {
                match dim {
                    Some(e) => {
                        let _ = write!(text, "[{}]", self.expr(e)?.0);
                    }
                    None => text.push_str("[]"),
                }
            }
            if let Some(init) = &v.init {
                let _ = write!(text, " = {}", self.init(init)?);
            }
            parts.push(text);
            if let Some(scope) = self.f.scopes.last_mut() {
                scope.insert(v.name.clone(), t);
            }
        }
        Ok(format!("{ind}{} {};", base.c(), parts.join(", ")))
    }

    fn init(&mut self, i: &Init) -> Result<String> {
        match i {
            Init::Expr(e) => Ok(self.expr(e)?.0),
            Init::List(l) => {
                let mut parts = Vec::new();
                for i in l {
                    parts.push(self.init(i)?);
                }
                Ok(format!("{{{}}}", parts.join(", ")))
            }
        }
    }

    // ---- expressions ----

    fn local(&self, name: &str) -> Option<Type> {
        self.f
            .scopes
            .iter()
            .rev()
            .find_map(|s| s.get(name))
            .cloned()
    }

    /// The instance variable `name` of the current class or a superclass, as
    /// a C path from `self`.
    fn ivar(&self, name: &str) -> Option<(String, Type)> {
        if matches!(self.f.kind, None | Some(MethodKind::Class)) {
            return None;
        }
        let class = self.f.class.as_deref()?;
        for (depth, c) in self.classes.chain(class).into_iter().enumerate() {
            if let Some(v) = c.ivars.iter().find(|v| v.name == name) {
                return Some((
                    format!("self->{}{name}", "super.".repeat(depth)),
                    v.ty.clone(),
                ));
            }
        }
        None
    }

    /// Whether `name` is a class here, not hidden by a variable.
    fn class_named(&self, name: &str) -> Option<ClassInfo> {
        if self.local(name).is_some() || self.globals.contains_key(name) {
            return None;
        }
        self.classes.get(name).cloned()
    }

    /// Whether `e` is something messages are sent to. Finding its type
    /// lowers it, so what that records is undone.
    fn is_receiver(&mut self, e: &Expr) -> Result<bool> {
        Ok(match &e.kind {
            ExprKind::SelfRef | ExprKind::Super => true,
            ExprKind::Ident(n) if self.class_named(n).is_some() => true,
            _ => {
                let (strings, selectors) = (self.strings.len(), self.selectors.clone());
                let object = self.expr(e)?.1.is_object();
                self.strings.truncate(strings);
                self.selectors = selectors;
                object
            }
        })
    }

    #[expect(
        clippy::too_many_lines,
        reason = "a flat dispatch over the kinds of expression"
    )]
    fn expr(&mut self, e: &Expr) -> Result<(String, Type)> {
        Ok(match &e.kind {
            ExprKind::Ident(n) => {
                if let Some(t) = self.local(n) {
                    (n.clone(), t)
                } else if let Some(v) = self.ivar(n) {
                    v
                } else if let Some(t) = self.globals.get(n) {
                    (n.clone(), t.clone())
                } else if let Some(c) = self.class_named(n) {
                    (format!("((id)&{})", c.cls_symbol()), Type::Class)
                } else {
                    (n.clone(), unknown())
                }
            }
            ExprKind::Number(s) => (s.clone(), unknown()),
            ExprKind::Str(s) => {
                let i = self.strings.len();
                self.strings.push(s.clone());
                (
                    format!("((id)&TO_str_{}_{i})", self.module),
                    Type::Obj(Some("TOString".into())),
                )
            }
            ExprKind::CStr(s) => (s.clone(), Type::C("const char *".into())),
            ExprKind::Nil => ("((id)0)".into(), Type::Obj(None)),
            ExprKind::Bool(b) => (if *b { "1" } else { "0" }.into(), Type::C("_Bool".into())),
            ExprKind::SelfRef => match (&self.f.kind, &self.f.class) {
                (Some(MethodKind::Class), Some(_)) => ("((id)self)".into(), Type::Class),
                (Some(_), Some(c)) => ("((id)self)".into(), Type::Obj(Some(c.clone()))),
                _ => return Err(Diag::new(e.pos, "`self` outside a method")),
            },
            ExprKind::Super => {
                return Err(Diag::new(e.pos, "`super` can only receive a message"));
            }
            ExprKind::Paren(x) => {
                let (s, t) = self.expr(x)?;
                (format!("({s})"), t)
            }
            ExprKind::Unary(op, x) => {
                let (s, t) = self.expr(x)?;
                let t = match *op {
                    "!" => Type::C("_Bool".into()),
                    "-" | "+" | "~" | "++" | "--" => t,
                    _ => unknown(),
                };
                (format!("{op}({s})"), t)
            }
            ExprKind::Postfix(op, x) => {
                let (s, t) = self.expr(x)?;
                (format!("{s}{op}"), t)
            }
            ExprKind::Binary(op, a, b) => {
                if *op == "="
                    && let ExprKind::Dot(recv, _) = &a.kind
                    && self.is_receiver(recv)?
                {
                    return Err(Diag::new(
                        e.pos,
                        "a property assignment is a statement: it gives no value",
                    ));
                }
                let (sa, ta) = self.expr(a)?;
                let (sb, _) = self.expr(b)?;
                let assigns = op.ends_with('=') && !["==", "!=", "<=", ">="].contains(op);
                let t = if assigns || ["+", "-", "*", "/", "%"].contains(op) {
                    ta
                } else {
                    unknown()
                };
                (format!("({sa} {op} {sb})"), t)
            }
            ExprKind::Cond(c, a, b) => {
                let sc = self.expr(c)?.0;
                let (sa, ta) = self.expr(a)?;
                let sb = self.expr(b)?.0;
                (format!("({sc} ? {sa} : {sb})"), ta)
            }
            ExprKind::Cast(ty, x) => {
                let t = self.classes.resolve(ty)?;
                let s = self.expr(x)?.0;
                (format!("(({}){s})", t.c()), t)
            }
            ExprKind::SizeofTy(ty) => {
                let t = self.classes.resolve(ty)?;
                (format!("sizeof({})", t.c()), Type::C("size_t".into()))
            }
            ExprKind::SizeofExpr(x) => {
                let s = self.expr(x)?.0;
                (format!("sizeof({s})"), Type::C("size_t".into()))
            }
            ExprKind::Index(a, i) => {
                let sa = self.expr(a)?.0;
                let si = self.expr(i)?.0;
                (format!("{sa}[{si}]"), unknown())
            }
            ExprKind::Arrow(x, name) => {
                let s = self.expr(x)?.0;
                (format!("{s}->{name}"), unknown())
            }
            ExprKind::Dot(x, name) => {
                if self.is_receiver(x)? {
                    self.send(x, name, &[], e.pos)?
                } else {
                    let s = self.expr(x)?.0;
                    (format!("{s}.{name}"), unknown())
                }
            }
            ExprKind::Message(recv, parts) => {
                let mut sel = String::new();
                let mut args = Vec::new();
                for (word, arg) in parts {
                    sel.push_str(word);
                    if let Some(a) = arg {
                        sel.push(':');
                        args.push(a.clone());
                    }
                }
                self.send(recv, &sel, &args, e.pos)?
            }
            ExprKind::Call(f, args) => self.call(f, args, e.pos)?,
        })
    }

    fn call(&mut self, f: &Expr, args: &[Arg], pos: Pos) -> Result<(String, Type)> {
        let labels: Vec<Option<&str>> = args.iter().map(|a| a.label.as_deref()).collect();
        let values: Vec<Expr> = args.iter().map(|a| a.value.clone()).collect();
        if let ExprKind::Dot(recv, name) = &f.kind
            && self.is_receiver(recv)?
        {
            return self.send(recv, &selector(name, &labels), &values, pos);
        }
        if let ExprKind::Ident(name) = &f.kind
            && let Some(class) = self.class_named(name)
        {
            return self.create(&class, &selector("init", &labels), &values, pos);
        }
        if let Some(l) = labels.iter().flatten().next() {
            return Err(Diag::new(
                pos,
                format!("a function call takes no labels, but `{l}:` is given"),
            ));
        }
        let (sf, tf) = self.expr(f)?;
        let mut parts = Vec::new();
        for v in &values {
            parts.push(self.expr(v)?.0);
        }
        let t = if matches!(f.kind, ExprKind::Ident(_)) {
            tf
        } else {
            unknown()
        };
        Ok((format!("{sf}({})", parts.join(", ")), t))
    }

    /// `C(…)`: `alloc`, then the initializer `init_sel`.
    fn create(
        &mut self,
        class: &ClassInfo,
        init_sel: &str,
        args: &[Expr],
        pos: Pos,
    ) -> Result<(String, Type)> {
        let Some(sig) = self.classes.instance_method(&class.name, init_sel).cloned() else {
            return Err(Diag::new(
                pos,
                format!("`{}` has no initializer `{init_sel}`", class.name),
            ));
        };
        let alloc = format!(
            "((id (*)(id, SEL))to_msgSend)((id)&{}, {})",
            class.cls_symbol(),
            self.sel("alloc")
        );
        let call = self.emit_send("to_msgSend", "id", &alloc, init_sel, &sig, args, pos)?;
        Ok((call, Type::Obj(Some(class.name.clone()))))
    }

    /// Sends `sel` with `args` to `recv`.
    fn send(&mut self, recv: &Expr, sel: &str, args: &[Expr], pos: Pos) -> Result<(String, Type)> {
        let not_found = |who: &str| Diag::new(pos, format!("{who} does not respond to `{sel}`"));
        if let ExprKind::Super = recv.kind {
            let (Some(kind), Some(class)) = (self.f.kind, self.f.class.clone()) else {
                return Err(Diag::new(recv.pos, "`super` outside a method"));
            };
            let info = self.classes.get(&class).expect("known").clone();
            let sup = info.superclass.clone().unwrap_or_else(|| ROOT.to_owned());
            let (sig, holder) = if kind == MethodKind::Class {
                (self.classes.class_method(&sup, sel), info.meta_symbol())
            } else {
                (self.classes.instance_method(&sup, sel), info.cls_symbol())
            };
            let Some(sig) = sig.cloned() else {
                return Err(not_found(&format!("`super` of `{class}`")));
            };
            if self.f.dealloc && sel == "dealloc" {
                return Err(Diag::new(
                    pos,
                    "`dealloc` is sent to `super` by the compiler, after the body",
                ));
            }
            self.f.uses_super = true;
            let r = format!("to_super(&TO_super, (id)self, {holder}.superclass)");
            let call = self.emit_send(
                "to_msgSendSuper",
                "struct TOSuper *",
                &r,
                sel,
                &sig,
                args,
                pos,
            )?;
            return Ok((call, sig.ret));
        }
        let (code, sig) = match &recv.kind {
            ExprKind::Ident(n) if self.class_named(n).is_some() => {
                let c = self.class_named(n).expect("checked");
                let Some(sig) = self.classes.class_method(&c.name, sel).cloned() else {
                    return Err(not_found(&format!("class `{}`", c.name)));
                };
                (format!("((id)&{})", c.cls_symbol()), sig)
            }
            ExprKind::SelfRef if self.f.kind == Some(MethodKind::Class) => {
                let c = self.f.class.clone().expect("in a class");
                let Some(sig) = self.classes.class_method(&c, sel).cloned() else {
                    return Err(not_found(&format!("class `{c}`")));
                };
                ("((id)self)".to_owned(), sig)
            }
            _ => {
                let (code, t) = self.expr(recv)?;
                let sig = match &t {
                    Type::Obj(Some(c)) => match self.classes.instance_method(c, sel) {
                        Some(s) => s.clone(),
                        None => return Err(not_found(&format!("`{c}`"))),
                    },
                    Type::Obj(None) => {
                        Self::unique(&self.classes.any_instance_method(sel), sel, pos)?
                    }
                    Type::Class => Self::unique(&self.classes.any_class_method(sel), sel, pos)?,
                    _ => {
                        return Err(Diag::new(
                            recv.pos,
                            format!(
                                "`{sel}` is sent to a value that is not an object; cast it to `id`"
                            ),
                        ));
                    }
                };
                (code, sig)
            }
        };
        let call = self.emit_send("to_msgSend", "id", &code, sel, &sig, args, pos)?;
        Ok((call, sig.ret))
    }

    /// The one type of `sel` among `sigs`.
    fn unique(sigs: &[&Sig], sel: &str, pos: Pos) -> Result<Sig> {
        let Some(first) = sigs.first() else {
            return Err(Diag::new(pos, format!("no class declares `{sel}`")));
        };
        if sigs.iter().any(|s| !s.same_c(first)) {
            return Err(Diag::new(
                pos,
                format!(
                    "classes declare `{sel}` with different types: give the receiver a class type"
                ),
            ));
        }
        Ok((*first).clone())
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_send(
        &mut self,
        entry: &str,
        receiver_type: &str,
        receiver: &str,
        sel: &str,
        sig: &Sig,
        args: &[Expr],
        pos: Pos,
    ) -> Result<String> {
        if args.len() != sig.params.len() {
            return Err(Diag::new(
                pos,
                format!(
                    "`{sel}` takes {} arguments, but {} are given",
                    sig.params.len(),
                    args.len()
                ),
            ));
        }
        let mut parts = vec![receiver.to_owned(), self.sel(sel)];
        for a in args {
            parts.push(self.expr(a)?.0);
        }
        Ok(format!(
            "(({}){entry})({})",
            sig.c_pointer(receiver_type),
            parts.join(", ")
        ))
    }
}
