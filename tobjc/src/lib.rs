//! # tobjc: Triune Objective-C
//!
//! The compiler from Triune Objective-C to Tri-C, and its runtime,
//! `libtobjc` ([ADR-0030], [ADR-0031]). The language is defined in
//! `tobjc/language.md`.
//!
//! This crate knows nothing of the operating system: it turns modules into
//! C text and holds the runtime's sources. `tos` compiles both with `tricc`
//! and links them with the C library of Triune OS.
//!
//! [ADR-0030]: https://github.com/francisceioseph/triune/blob/main/docs/adr/0030-triune-objective-c.md
//! [ADR-0031]: https://github.com/francisceioseph/triune/blob/main/docs/adr/0031-tobjc-runtime-abi.md

pub mod ast;
pub mod classes;
pub mod diag;
pub mod interface;
pub mod lex;
pub mod lower;
pub mod parse;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;

pub use interface::Loader;
pub use lower::{ExtensionRef, Output};

/// Compiles module `text`, read from `file`, to Tri-C. `loader` gives the
/// interface (`.toi`) of each module it imports, directly or not.
///
/// # Errors
///
/// Returns the first error, as `file:line:col: error: message`.
pub fn compile(file: &str, text: &str, loader: Loader<'_>) -> Result<Output, String> {
    compile_keeping(file, text, loader, None)
}

/// As [`compile`], with only the methods whose selectors are in `keep`, if
/// given, in the module's tables of methods (ADR-0040).
///
/// # Errors
///
/// As [`compile`].
pub fn compile_keeping(
    file: &str,
    text: &str,
    loader: Loader<'_>,
    keep: Option<&BTreeSet<String>>,
) -> Result<Output, String> {
    let render = |d: diag::Diag| d.render(file, text);
    let tokens = lex::tokens(text).map_err(render)?;
    let name = match (tokens.first(), tokens.get(1)) {
        (
            Some(t),
            Some(lex::Token {
                kind: lex::Kind::Ident(n),
                ..
            }),
        ) if t.kind == lex::Kind::Ident("module".into()) => n.clone(),
        _ => String::new(),
    };
    // Every module but the Foundation itself imports it (ADR-0035).
    let mut builtin: Vec<String> = classes::Classes::foundation()
        .names()
        .map(str::to_owned)
        .collect();
    let mut implicit = Vec::new();
    if name != FOUNDATION {
        let f = interface::parse_text(FOUNDATION, &foundation().interface, &builtin)?;
        for item in &f.items {
            if let ast::Item::Class(c) = item {
                builtin.push(c.name.clone());
            }
        }
        implicit.push(f);
    }
    let names: Vec<&str> = builtin.iter().map(String::as_str).collect();
    let with_foundation = |n: &str| {
        if n == FOUNDATION {
            Ok(foundation().interface.clone())
        } else {
            loader(n)
        }
    };
    let mut interfaces = interface::load(&name, file, &tokens, &names, &with_foundation)?;
    if !interfaces.iter().any(|m| m.name == FOUNDATION) {
        interfaces.splice(0..0, implicit);
    }
    let mut visible: Vec<String> = builtin.clone();
    let module_imports = parse::imports(&tokens);
    for m in &interfaces {
        if module_imports.iter().any(|(n, _)| *n == m.name) {
            for item in &m.items {
                match item {
                    ast::Item::Class(c) => visible.push(c.name.clone()),
                    ast::Item::Protocol(p) => visible.push(p.name.clone()),
                    _ => {}
                }
            }
        }
    }
    let visible: Vec<&str> = visible.iter().map(String::as_str).collect();
    let module = parse::parse(tokens, &visible).map_err(render)?;
    lower::lower_keeping(&module, file, &interfaces, keep).map_err(render)
}

/// The C of [`Output`], with all that `tobjc` made of one line of the source on
/// one line, so that the compiler reports its errors, and a debugger shows its
/// instructions, at that line.
#[must_use]
pub fn joined_lines(c: &str) -> String {
    let mut out = String::with_capacity(c.len());
    // The directive that holds, once there is one.
    let mut line = "";
    let mut open = false;
    for text in c.lines() {
        if text.trim_start().starts_with('#') {
            if open {
                out.push('\n');
                open = false;
            }
            if text.trim_start().starts_with("#line ") {
                line = text;
            } else if !line.is_empty() {
                // Another directive takes a line of its own.
                out.push_str(text);
                out.push('\n');
                out.push_str(line);
                out.push('\n');
                continue;
            }
            out.push_str(text);
            out.push('\n');
        } else if line.is_empty() {
            out.push_str(text);
            out.push('\n');
        } else {
            out.push_str(text);
            if text.contains("//") {
                // It may be a comment, which ends with its line.
                out.push('\n');
                out.push_str(line);
                out.push('\n');
                open = false;
            } else {
                out.push(' ');
                open = true;
            }
        }
    }
    if open {
        out.push('\n');
    }
    out
}

/// The name of the Foundation module.
const FOUNDATION: &str = "Foundation";

/// The source of the Foundation module, `runtime/Foundation.to`: the
/// classes written in Triune Objective-C (ADR-0035).
pub const FOUNDATION_SOURCE: &str = include_str!("../runtime/Foundation.to");

/// The Foundation module, compiled once: its C, which `libtobjc` holds,
/// its selectors and extensions, and its interface, which every other module imports.
///
/// # Panics
///
/// If `runtime/Foundation.to` does not compile, which the tests rule out.
#[must_use]
pub fn foundation() -> &'static Output {
    static OUT: std::sync::OnceLock<Output> = std::sync::OnceLock::new();
    OUT.get_or_init(|| {
        let file = runtime_dir().join("Foundation.to");
        compile(&file.display().to_string(), FOUNDATION_SOURCE, &no_imports)
            .unwrap_or_else(|e| panic!("the Foundation does not compile: {e}"))
    })
}

/// The selectors a program names, from the modules it is built of
/// (ADR-0040): those `libtobjc` sends and names in its C, those every
/// module names outside its methods, and, until none is added, those
/// named by the methods of the selectors already found.
#[must_use]
pub fn named_selectors(modules: &[&Output]) -> BTreeSet<String> {
    let mut named: BTreeSet<String> = RUNTIME_SELECTORS.iter().map(|&s| s.to_owned()).collect();
    for f in RUNTIME {
        if let Ok(text) = std::fs::read_to_string(runtime_dir().join(f)) {
            named.extend(selectors_in_c(&text));
        }
    }
    for m in modules {
        named.extend(m.mentions.iter().cloned());
    }
    loop {
        let before = named.len();
        for m in modules {
            for (sel, inner) in &m.method_mentions {
                if named.contains(sel) {
                    named.extend(inner.iter().cloned());
                }
            }
        }
        if named.len() == before {
            return named;
        }
    }
}

/// A loader for a module that imports nothing.
///
/// # Errors
///
/// Always: there is no interface to give.
pub fn no_imports(name: &str) -> Result<String, String> {
    Err(format!("no interface of `{name}` is available"))
}

/// The directory of the runtime's sources: `tobjc.h`, the header of the
/// generated C, and the files of [`RUNTIME`].
#[must_use]
pub fn runtime_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("runtime")
}

/// The start-up code of a program, in [`runtime_dir`].
pub const START: &str = "start.s";

/// The files of `libtobjc`, in [`runtime_dir`]: the trampolines that send
/// messages, the lookup and reference counts, and the Foundation classes.
pub const RUNTIME: &[&str] = &["msgsend.s", "runtime.c", "foundation.c", "tasks.c"];

/// The selectors that `libtobjc` itself uses, which it defines
/// too.
pub const RUNTIME_SELECTORS: &[&str] = &[
    "alloc",
    "init",
    "retain",
    "release",
    "dealloc",
    "class",
    "respondsTo:",
    "description",
    "initWithCString:",
    "length",
    "cString",
    "print",
    "add:",
    "set:forKey:",
];

/// The C name of selector `sel`: `TO_sel_` and the name with each `:`
/// replaced by `_` (ADR-0031).
#[must_use]
pub fn selector_symbol(sel: &str) -> String {
    format!("TO_sel_{}", sel.replace(':', "_"))
}

/// The selectors that C text refers to, by the names of their symbols,
/// with each `_` after `TO_sel_` read back as `:`. For C written by hand,
/// whose selectors contain no `_`.
#[must_use]
pub fn selectors_in_c(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = text;
    while let Some(at) = rest.find("TO_sel_") {
        let before = rest[..at].chars().next_back();
        rest = &rest[at + "TO_sel_".len()..];
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        if end > 0 {
            found.insert(rest[..end].replace('_', ":"));
        }
        rest = &rest[end..];
    }
    found
}

/// Two different selectors whose C names are the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectorClash(pub String, pub String);

impl std::fmt::Display for SelectorClash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "selectors `{}` and `{}` have the same C name `{}`",
            self.0,
            self.1,
            selector_symbol(&self.0)
        )
    }
}

/// Why a program's modules cannot be linked together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProgramError {
    /// Two selectors have the same C name.
    Selectors(SelectorClash),
    /// Two extensions give a class the same method.
    Extensions {
        /// The class.
        class: String,
        /// The selector.
        selector: String,
        /// The two extensions' symbols.
        symbols: (String, String),
    },
}

impl std::fmt::Display for ProgramError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProgramError::Selectors(c) => c.fmt(f),
            ProgramError::Extensions {
                class,
                selector,
                symbols: (a, b),
            } => write!(
                f,
                "extensions `{a}` and `{b}` both give `{class}` the method `{selector}`"
            ),
        }
    }
}

impl From<SelectorClash> for ProgramError {
    fn from(c: SelectorClash) -> Self {
        ProgramError::Selectors(c)
    }
}

/// The C text that defines, once, every selector of `selectors` that is not
/// in `given`, the selectors of the libraries that the program or library
/// uses (ADR-0031, ADR-0083).
///
/// # Errors
///
/// Returns the first two selectors, of both sets, whose C names clash.
pub fn selector_module(
    selectors: &BTreeSet<String>,
    given: &BTreeSet<String>,
) -> Result<String, SelectorClash> {
    let mut by_symbol: BTreeMap<String, &str> = BTreeMap::new();
    for sel in selectors.union(given) {
        if let Some(other) = by_symbol.insert(selector_symbol(sel), sel) {
            return Err(SelectorClash(other.to_owned(), sel.clone()));
        }
    }
    let mut out = String::from(
        "/* The program module, generated by tobjc (ADR-0031). */\n#include <tobjc.h>\n\n",
    );
    for (symbol, sel) in by_symbol {
        if !given.contains(sel) {
            let _ = writeln!(out, "const char {symbol}[] = \"{sel}\";");
        }
    }
    Ok(out)
}

/// The program module (ADR-0031): [`selector_module`], and the list of
/// `extensions` (ADR-0032), those of the libraries included.
///
/// # Errors
///
/// As [`selector_module`], or returns the first two extensions that give a
/// class the same method.
pub fn program_module(
    selectors: &BTreeSet<String>,
    given: &BTreeSet<String>,
    extensions: &[ExtensionRef],
) -> Result<String, ProgramError> {
    let mut methods: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    for e in extensions {
        for sel in &e.selectors {
            if let Some(other) = methods.insert((&e.class, sel), &e.symbol) {
                return Err(ProgramError::Extensions {
                    class: e.class.clone(),
                    selector: sel.clone(),
                    symbols: (other.to_owned(), e.symbol.clone()),
                });
            }
        }
    }
    let mut out = selector_module(selectors, given)?;
    out.push('\n');
    for e in extensions {
        let _ = writeln!(out, "extern struct TOExtension {};", e.symbol);
    }
    out.push_str("struct TOExtension *TO_extensions[] = {");
    for e in extensions {
        let _ = write!(out, "&{}, ", e.symbol);
    }
    out.push_str("NULL};\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|&s| s.to_owned()).collect()
    }

    #[test]
    fn all_c_of_a_line_is_on_one() {
        let c =
            "a;\nb;\n#line 3 \"x\"\nc;\nd;\n#line 4 \"x\"\ne = \"http://f\";\ng;\n#undef h\ni;\n";
        let joined = "a;\nb;\n#line 3 \"x\"\nc; d; \n#line 4 \"x\"\ne = \"http://f\";\n\
                      #line 4 \"x\"\ng; \n#undef h\n#line 4 \"x\"\ni; \n";
        assert_eq!(joined_lines(c), joined);
    }

    #[test]
    fn selectors_are_read_from_c() {
        let c = "x = to_msgSend(o, TO_sel_initWithName_legs_); y = MY_TO_sel_no;";
        let found: Vec<String> = selectors_in_c(c).into_iter().collect();
        assert_eq!(found, ["initWithName:legs:"]);
    }

    #[test]
    fn the_program_module_defines_each_selector_once() {
        let text = program_module(&set(&["speak", "init"]), &set(&["init", "add:"]), &[]).unwrap();
        assert_eq!(text.matches("TO_sel_speak[]").count(), 1);
        assert!(!text.contains("TO_sel_init[]"), "a library defines it");
        let text = selector_module(&set(&["respondsTo:"]), &set(&[])).unwrap();
        assert!(text.contains("const char TO_sel_respondsTo_[] = \"respondsTo:\";"));
    }

    #[test]
    fn selectors_that_mangle_alike_are_an_error() {
        for (new, given) in [(&["a_:", "a:_"][..], &[][..]), (&["a_:"], &["a:_"])] {
            let err = program_module(&set(new), &set(given), &[]).unwrap_err();
            assert_eq!(err.to_string().matches("TO_sel_a__").count(), 1);
        }
    }

    #[test]
    fn two_extensions_cannot_give_a_class_the_same_method() {
        let ext = |symbol: &str| ExtensionRef {
            symbol: symbol.into(),
            class: "TO_cls_Foundation_TOString".into(),
            selectors: vec!["shout".into()],
        };
        let text = program_module(&set(&[]), &set(&[]), &[ext("TO_ext_A_TOString")]).unwrap();
        assert!(text.contains("struct TOExtension *TO_extensions[] = {&TO_ext_A_TOString, NULL};"));
        let both = [ext("TO_ext_A_TOString"), ext("TO_ext_B_TOString")];
        let err = program_module(&set(&[]), &set(&[]), &both).unwrap_err();
        assert!(err.to_string().contains("both give"), "{err}");
    }
}
