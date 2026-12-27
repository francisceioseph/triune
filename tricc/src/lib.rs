//! # tricc: the Tri-C compiler
//!
//! Compiles Tri-C, standard C under the Binary-in-Ternary model plus the
//! ternary types of spec §11.7, to TAS assembly (spec chapter 10), in the
//! stages of ADR-0022:
//!
//! | Stage | Module | `--emit` |
//! |-------|--------|----------|
//! | lexer | [`lex`] | `tokens` |
//! | preprocessor | [`pp`] | (`-E`) |
//! | parser and semantic analysis | [`parse`], [`sema`], [`types`], [`ast`] | `ast` |
//! | IR generation, in SSA form | [`irgen`], [`ir`] | `ir` |
//! | optimization, and out of SSA | [`opt`] | `ir-opt` |
//! | register allocation and assembly | [`codegen`] | `asm` |
//!
//! The assembler and linker are the `tas` and `tld` crates; [`build`] runs
//! them on the output, with the runtime of [`RUNTIME`].
//!
//! ```
//! let src = "int main(void) { return 6 * 7; }";
//! let asm = tricc::compile("t.c", src, &tricc::Options::default(), tricc::Stage::Asm).unwrap();
//! assert!(asm.text.contains("main:"));
//! ```

// Operands are named `a`, `b`, `x`, `y`, as in the specification's
// pseudocode; compiler functions often have more than four of them.
#![allow(clippy::many_single_char_names)]

pub mod ast;
pub mod codegen;
pub mod diag;
pub mod ir;
pub mod irgen;
pub mod lex;
pub mod opt;
pub mod parse;
pub mod pp;
pub mod sema;
pub mod types;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use diag::{Diagnostic, Result};
use lex::{Kind, Token};
use tisa::object::Object;

/// The runtime linked with every program: start-up code and support
/// routines, written in TAS (ADR-0022), and floating point, in Tri-C
/// (ADR-0095).
pub const RUNTIME: &[(&str, &str)] = &[
    ("crt0.s", include_str!("../runtime/crt0.s")),
    ("rt.s", include_str!("../runtime/rt.s")),
    ("float.c", include_str!("../runtime/float.c")),
];

/// Where compilation stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// After preprocessing, as C text (`-E`).
    Preprocessed,
    /// The preprocessed tokens, one per line.
    Tokens,
    /// The typed syntax tree.
    Ast,
    /// The IR in SSA form, before optimization.
    Ir,
    /// The IR after optimization, still in SSA form.
    IrOpt,
    /// TAS assembly.
    Asm,
}

/// Compiler options.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Directories searched by `#include` after the including file's own.
    pub include_dirs: Vec<PathBuf>,
    /// Whether the assembly tells the source line of each instruction.
    pub debug: bool,
}

/// The text a stage produced, and the warnings found on the way.
#[derive(Clone, Debug)]
pub struct Output {
    /// The output of the last stage.
    pub text: String,
    /// Warnings, in source order.
    pub warnings: Vec<Diagnostic>,
}

/// Compiles the file `name`, whose contents are `source`, reading included
/// files from the file system.
///
/// # Errors
///
/// Returns the first error in the program.
pub fn compile(name: &str, source: &str, options: &Options, stop: Stage) -> Result<Output> {
    let read = |p: &Path| std::fs::read_to_string(p);
    compile_with(name, source, options, stop, &read)
}

/// As [`compile`], reading included files with `read`.
///
/// # Errors
///
/// Returns the first error in the program.
pub fn compile_with(
    name: &str,
    source: &str,
    options: &Options,
    stop: Stage,
    read: pp::Reader<'_>,
) -> Result<Output> {
    let (toks, sources) = pp::preprocess_sources(name, source, &options.include_dirs, read)?;
    let explain = |mut d: Diagnostic| {
        sources.explain(&mut d, read);
        d
    };
    let mut out = stages(toks, name, options.debug, stop).map_err(explain)?;
    out.warnings = out.warnings.into_iter().map(explain).collect();
    Ok(out)
}

/// The stages after preprocessing.
fn stages(toks: Vec<Token>, name: &str, debug: bool, stop: Stage) -> Result<Output> {
    match stop {
        Stage::Preprocessed => return Ok(plain(text_of(&toks))),
        Stage::Tokens => return Ok(plain(dump_tokens(&toks))),
        _ => {}
    }
    let (unit, warnings) = parse::parse(toks, name)?;
    let done = |text: String| {
        Ok(Output {
            text,
            warnings: warnings.clone(),
        })
    };
    if stop == Stage::Ast {
        return done(unit.dump());
    }
    let mut module = irgen::lower(&unit)?;
    if stop == Stage::Ir {
        return done(module.dump());
    }
    for f in &mut module.funcs {
        opt::optimize(f);
    }
    if stop == Stage::IrOpt {
        return done(module.dump());
    }
    for f in &mut module.funcs {
        opt::leave_ssa(f);
        opt::thread(f);
        opt::duplicate_tests(f);
        opt::sink(f);
    }
    done(codegen::emit(&module, name, debug)?)
}

fn plain(text: String) -> Output {
    Output {
        text,
        warnings: Vec::new(),
    }
}

/// Tokens as C text, one source line per line.
fn text_of(toks: &[Token]) -> String {
    let mut s = String::new();
    for (i, t) in toks.iter().enumerate() {
        if i > 0 {
            if t.bol {
                s.push('\n');
            } else if t.space {
                s.push(' ');
            }
        }
        s.push_str(&t.spelling());
    }
    s.push('\n');
    s
}

fn dump_tokens(toks: &[Token]) -> String {
    let mut s = String::new();
    for t in toks {
        let kind = match &t.kind {
            Kind::Ident(_) => "ident",
            Kind::Number(_) => "number",
            Kind::Char(_) => "char",
            Kind::Str(_) | Kind::Wide(_) => "string",
            Kind::Punct(_) => "punct",
            Kind::FileEnd => "end",
        };
        let _ = writeln!(
            s,
            "{}:{}:{} {kind} {}",
            t.pos.file,
            t.pos.line,
            t.pos.col,
            t.spelling()
        );
    }
    s
}

/// The file of [`RUNTIME`] with floating point: only programs that use it
/// have it.
pub const FLOAT: &str = "float.c";

/// Whether `object` calls a function of [`FLOAT`].
fn uses_float(object: &Object) -> bool {
    let (_, text) = RUNTIME
        .iter()
        .find(|(n, _)| *n == FLOAT)
        .expect("tricc has it");
    object
        .externs
        .iter()
        .any(|name| name.starts_with("__") && text.contains(&format!(" {name}(")))
}

/// One input of [`build`]: C source, assembly or an object.
#[derive(Clone, Debug)]
pub enum Input {
    /// A C file: name and contents.
    C(String, String),
    /// An assembly file: name and contents.
    Asm(String, String),
    /// An object.
    Object(String, Object),
}

/// Compiles or assembles `inputs`, links them with the runtime and returns
/// the program image, with the warnings found.
///
/// # Errors
///
/// Returns the messages of the first stage that fails.
pub fn build(
    inputs: &[Input],
    options: &Options,
) -> core::result::Result<(tisa::image::Image, Vec<Diagnostic>), Vec<String>> {
    let mut objects = Vec::new();
    let mut warnings = Vec::new();
    let mut add = |input: Input, objects: &mut Vec<tld::Input>| {
        let (name, object) = match input {
            Input::C(name, text) => {
                let out =
                    compile(&name, &text, options, Stage::Asm).map_err(|e| vec![e.to_string()])?;
                warnings.extend(out.warnings);
                let obj = assemble(&name, &out.text)?;
                (name, obj)
            }
            Input::Asm(name, text) => {
                let obj = assemble(&name, &text)?;
                (name, obj)
            }
            Input::Object(name, obj) => (name, obj),
        };
        objects.push(tld::Input { name, object });
        Ok::<_, Vec<String>>(())
    };
    for input in inputs.iter().cloned() {
        add(input, &mut objects)?;
    }
    for (name, text) in RUNTIME {
        let (path, text) = (format!("<runtime>/{name}"), (*text).to_string());
        if *name != FLOAT {
            add(Input::Asm(path, text), &mut objects)?;
        } else if objects.iter().any(|o| uses_float(&o.object)) {
            add(Input::C(path, text), &mut objects)?;
        }
    }
    let linked =
        tld::link(&objects).map_err(|es| es.iter().map(ToString::to_string).collect::<Vec<_>>())?;
    Ok((linked.image, warnings))
}

/// Assembles `text` into an object; includes are relative to `name`.
///
/// # Errors
///
/// Returns the assembler's messages.
pub fn assemble(name: &str, text: &str) -> core::result::Result<Object, Vec<String>> {
    let dir = Path::new(name).parent().unwrap_or_else(|| Path::new("."));
    tas::assemble_object(text, dir).map_err(|es| messages(name, &es))
}

/// As [`assemble`], with the source line of every instruction: those that
/// [`Options::debug`] put in the text, or else the lines of `text`.
///
/// # Errors
///
/// Returns the assembler's messages.
pub fn assemble_debug(name: &str, text: &str) -> core::result::Result<Object, Vec<String>> {
    let dir = Path::new(name).parent().unwrap_or_else(|| Path::new("."));
    tas::assemble_object_debug(text, name, dir).map_err(|es| messages(name, &es))
}

fn messages(name: &str, errors: &[tas::Diagnostic]) -> Vec<String> {
    errors.iter().map(|e| format!("{name}: {e}")).collect()
}
