//! Interfaces, `.toi` files (ADR-0032): what a module makes public, written
//! by `tobjc` when it compiles the module and read by the modules that
//! import it.
//!
//! An interface is text in the language itself, which the parser reads with
//! [`parse_interface`]: the module's `cimport` and `import` lines, then its
//! public classes, extensions, functions and variables, with methods and
//! functions declared without bodies. A public class lists all its
//! instance variables, public or not, because a subclass in another module
//! lays its own out after them.

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::ast::{Item, Method, MethodKind, Module, Param, Ty};
use crate::diag::Pos;
use crate::lex;
use crate::parse::{imports, parse_interface};

/// Reads the text of the interface `M.toi` of a module `M`.
pub type Loader<'a> = &'a dyn Fn(&str) -> Result<String, String>;

/// The interface of module `m`.
#[must_use]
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
    for item in &m.items {
        match item {
            Item::Class(c) if c.public => {
                let _ = write!(out, "\npublic class {}", c.name);
                if let Some(s) = &c.superclass {
                    let _ = write!(out, " : {s}");
                }
                out.push_str(" {\n");
                for f in &c.fields {
                    let vis = if f.private {
                        "private"
                    } else if f.public {
                        "public"
                    } else {
                        "internal"
                    };
                    let ro = if f.readonly { " readonly" } else { "" };
                    let _ = writeln!(out, "    {vis}{ro} {} {};", ty(&f.ty), f.name);
                }
                methods(&mut out, &c.methods);
                out.push_str("}\n");
            }
            Item::Extension(e) if e.public => {
                let _ = writeln!(out, "\npublic extension {} {{", e.class);
                methods(&mut out, &e.methods);
                out.push_str("}\n");
            }
            Item::Func(f) if f.public => {
                let _ = writeln!(
                    out,
                    "\npublic func {}({}){};",
                    f.name,
                    params(&f.params),
                    ret(f.ret.as_ref())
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
            ret(m.ret.as_ref())
        );
    }
}

fn ty(t: &Ty) -> String {
    let mut s = t.words.join(" ");
    if t.stars > 0 {
        s.push(' ');
        s.push_str(&"*".repeat(t.stars));
    }
    s
}

fn ret(t: Option<&Ty>) -> String {
    t.map_or_else(String::new, |t| format!(" -> {}", ty(t)))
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
        let tokens = lex::tokens(&text).map_err(|d| d.render(&file))?;
        self.stack.push(name.to_owned());
        for (dep, pos) in imports(&tokens) {
            self.module(&dep, &file, pos)?;
        }
        self.stack.pop();
        let known: Vec<&str> = self.classes.iter().map(String::as_str).collect();
        let m = parse_interface(tokens, &known).map_err(|d| d.render(&file))?;
        if m.name != name {
            return Err(at(format!("`{file}` is the interface of `{}`", m.name)));
        }
        for item in &m.items {
            if let Item::Class(c) = item {
                self.classes.push(c.name.clone());
            }
        }
        self.done.push(m);
        Ok(())
    }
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
