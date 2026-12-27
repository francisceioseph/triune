//! The `tricc` command: compiles Tri-C files, and assembles and links them
//! with the runtime into a program image, as `cc` does (ADR-0022).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tisa::object::Object;
use tricc::{Input, Options, Stage};

const USAGE: &str = "\
Usage: tricc [OPTIONS] FILE...

Compiles C files (.c), assembles TAS files (.s) and links them, with TRIUNE
objects (.tob) and the runtime, into a TRIUNE-IMAGE 1 program for tvm.

Options:
  -o FILE           write the output to FILE (default a.tim, or FILE.s / FILE.tob)
  -S                stop after compiling: write TAS assembly
  -c                stop after assembling: write objects
  -E                stop after preprocessing: write the C text
  --emit=STAGE      write one stage: tokens, ast, ir, ir-opt or asm
  -g                tell the source line of each instruction, for a debugger
  -I DIR            search DIR for #include files
  -h, --help        print this help
";

const EXIT_INPUT: u8 = 1;
const EXIT_USAGE: u8 = 64;
const EXIT_IO: u8 = 74;

#[derive(Debug, Default)]
struct Args {
    files: Vec<String>,
    output: Option<String>,
    stop: Option<Stop>,
    include_dirs: Vec<PathBuf>,
    debug: bool,
}

/// Where the driver stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Stage(Stage),
    Object,
}

fn parse_args(mut it: impl Iterator<Item = String>) -> Result<Option<Args>, String> {
    let mut a = Args::default();
    let set = |a: &mut Args, s: Stop| -> Result<(), String> {
        if a.stop.is_some_and(|x| x != s) {
            return Err("choose one of -S, -c, -E and --emit".into());
        }
        a.stop = Some(s);
        Ok(())
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "-o" => a.output = Some(it.next().ok_or("-o needs a file name")?),
            "-S" => set(&mut a, Stop::Stage(Stage::Asm))?,
            "-c" => set(&mut a, Stop::Object)?,
            "-E" => set(&mut a, Stop::Stage(Stage::Preprocessed))?,
            "-g" => a.debug = true,
            "-I" => a
                .include_dirs
                .push(it.next().ok_or("-I needs a directory")?.into()),
            s if s.starts_with("-I") => a.include_dirs.push(s[2..].into()),
            s if s.starts_with("--emit=") => {
                let stage = match &s[7..] {
                    "tokens" => Stage::Tokens,
                    "ast" => Stage::Ast,
                    "ir" => Stage::Ir,
                    "ir-opt" => Stage::IrOpt,
                    "asm" => Stage::Asm,
                    other => return Err(format!("unknown stage {other}")),
                };
                set(&mut a, Stop::Stage(stage))?;
            }
            s if s.starts_with('-') && s.len() > 1 => return Err(format!("unknown option {s}")),
            _ => a.files.push(arg),
        }
    }
    if a.files.is_empty() {
        return Err("no input files".into());
    }
    Ok(Some(a))
}

fn read(path: &str) -> Result<String, (u8, String)> {
    fs::read_to_string(path).map_err(|e| (EXIT_IO, format!("{path}: {e}")))
}

fn write(path: Option<&str>, text: &str) -> Result<(), (u8, String)> {
    if let Some(p) = path {
        fs::write(p, text).map_err(|e| (EXIT_IO, format!("{p}: {e}")))
    } else {
        print!("{text}");
        Ok(())
    }
}

fn input_error(messages: &[String]) -> (u8, String) {
    (EXIT_INPUT, messages.join("\n"))
}

/// The output file for `input` when it is compiled alone to `ext`.
fn derived(input: &str, ext: &str) -> String {
    Path::new(input)
        .with_extension(ext)
        .to_string_lossy()
        .into_owned()
}

fn run(a: &Args) -> Result<(), (u8, String)> {
    let options = Options {
        include_dirs: a.include_dirs.clone(),
        debug: a.debug,
    };
    let per_file = matches!(a.stop, Some(Stop::Object | Stop::Stage(_)));
    if per_file && a.output.is_some() && a.files.len() > 1 {
        return Err((
            EXIT_USAGE,
            "-o with -S, -c, -E or --emit needs one input file".into(),
        ));
    }
    match a.stop {
        Some(Stop::Stage(stage)) => {
            for f in &a.files {
                let text = read(f)?;
                let out = tricc::compile(f, &text, &options, stage)
                    .map_err(|e| (EXIT_INPUT, e.to_string()))?;
                warn(&out.warnings);
                let path = a
                    .output
                    .clone()
                    .or_else(|| (stage == Stage::Asm).then(|| derived(f, "s")));
                write(path.as_deref(), &out.text)?;
            }
            Ok(())
        }
        Some(Stop::Object) => {
            for f in &a.files {
                let text = read(f)?;
                let asm = if Path::new(f).extension().is_some_and(|e| e == "c") {
                    let out = tricc::compile(f, &text, &options, Stage::Asm)
                        .map_err(|e| (EXIT_INPUT, e.to_string()))?;
                    warn(&out.warnings);
                    out.text
                } else {
                    text
                };
                let obj = if a.debug {
                    tricc::assemble_debug(f, &asm)
                } else {
                    tricc::assemble(f, &asm)
                }
                .map_err(|e| input_error(&e))?;
                let name = Path::new(f)
                    .file_name()
                    .map_or(f.clone(), |n| n.to_string_lossy().into_owned());
                let path = a.output.clone().unwrap_or_else(|| derived(f, "tob"));
                write(
                    Some(&path),
                    &obj.to_text(&format!("Compiled by tricc from {name}.")),
                )?;
            }
            Ok(())
        }
        None => {
            let mut inputs = Vec::new();
            for f in &a.files {
                let text = read(f)?;
                let input = match Path::new(f).extension().and_then(|e| e.to_str()) {
                    Some("c") => Input::C(f.clone(), text),
                    Some("tob") => Input::Object(
                        f.clone(),
                        Object::parse(&text).map_err(|e| (EXIT_INPUT, format!("{f}: {e}")))?,
                    ),
                    _ => Input::Asm(f.clone(), text),
                };
                inputs.push(input);
            }
            let (image, warnings) = tricc::build(&inputs, &options).map_err(|e| input_error(&e))?;
            warn(&warnings);
            let path = a.output.clone().unwrap_or_else(|| "a.tim".into());
            write(
                Some(&path),
                &format!("# Built by tricc from {}.\n{image}", a.files.join(", ")),
            )
        }
    }
}

fn warn(ws: &[tricc::diag::Diagnostic]) {
    for w in ws {
        eprintln!("{w}");
    }
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(Some(a)) => a,
        Ok(None) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("tricc: {e}\n\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, message)) => {
            eprintln!("{message}");
            ExitCode::from(code)
        }
    }
}
