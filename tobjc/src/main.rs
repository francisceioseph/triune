//! `tobjc`: compiles a Triune Objective-C module to Tri-C.

use std::process::ExitCode;

const USAGE: &str = "Usage: tobjc FILE.to [-o FILE.c]

Compiles a Triune Objective-C module (tobjc/language.md) to Tri-C, which
tricc compiles. The C includes <tobjc.h>, from tobjc/runtime/. A program
also needs libtobjc and a program module that defines its selectors
(ADR-0031); tos builds both for the programs of Triune OS.

Options:
  -o FILE      write the C to FILE (default: FILE.c next to the module)
  -h, --help   print this help

Exit status: 0 success; 1 errors in the module; 64 usage error; 74 I/O error.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut input = None;
    let mut output = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-o" if i + 1 < args.len() => {
                output = Some(args[i + 1].clone());
                i += 1;
            }
            a if !a.starts_with('-') && input.is_none() => input = Some(a.to_owned()),
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(64);
            }
        }
        i += 1;
    }
    let Some(input) = input else {
        eprintln!("{USAGE}");
        return ExitCode::from(64);
    };
    let text = match std::fs::read_to_string(&input) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("tobjc: {input}: {e}");
            return ExitCode::from(74);
        }
    };
    let out = match tobjc::compile(&input, &text) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let path = output.unwrap_or_else(|| {
        let stem = input.strip_suffix(".to").unwrap_or(&input);
        format!("{stem}.c")
    });
    if let Err(e) = std::fs::write(&path, out.c) {
        eprintln!("tobjc: {path}: {e}");
        return ExitCode::from(74);
    }
    ExitCode::SUCCESS
}
