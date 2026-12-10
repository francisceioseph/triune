//! `tobjc`: compiles a Triune Objective-C module to Tri-C.

use std::process::ExitCode;

const USAGE: &str = "Usage: tobjc FILE.to [-o FILE.c] [-i FILE.toi] [-I DIR]...

Compiles a Triune Objective-C module (tobjc/language.md) to Tri-C, which
tricc compiles, and writes its interface, which the modules that import it
read (ADR-0032). The C includes <tobjc.h>, from tobjc/runtime/. A program
also needs libtobjc and a program module that defines its selectors
(ADR-0031); tos builds both for the programs of Triune OS.

Options:
  -o FILE      write the C to FILE (default: FILE.c next to the module)
  -i FILE      write the interface to FILE (default: FILE.toi next to it)
  -I DIR       look for the interfaces M.toi of imported modules in DIR,
               after the module's own directory
  -h, --help   print this help

Exit status: 0 success; 1 errors in the module; 64 usage error; 74 I/O error.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut input = None;
    let mut output = None;
    let mut interface = None;
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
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
            "-i" if i + 1 < args.len() => {
                interface = Some(args[i + 1].clone());
                i += 1;
            }
            "-I" if i + 1 < args.len() => {
                dirs.push(args[i + 1].clone().into());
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
    let here = std::path::Path::new(&input)
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    dirs.insert(0, here);
    let loader = |name: &str| {
        dirs.iter()
            .map(|d| d.join(format!("{name}.toi")))
            .find(|p| p.exists())
            .ok_or_else(|| format!("no {name}.toi found"))
            .and_then(|p| std::fs::read_to_string(&p).map_err(|e| e.to_string()))
    };
    let out = match tobjc::compile(&input, &text, &loader) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let stem = input.strip_suffix(".to").unwrap_or(&input);
    let path = output.unwrap_or_else(|| format!("{stem}.c"));
    let toi = interface.unwrap_or_else(|| format!("{stem}.toi"));
    for (path, text) in [(path, out.c), (toi, out.interface)] {
        if let Err(e) = std::fs::write(&path, text) {
            eprintln!("tobjc: {path}: {e}");
            return ExitCode::from(74);
        }
    }
    ExitCode::SUCCESS
}
