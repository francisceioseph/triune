//! The `tld` command: links TRIUNE objects into a program image, or into
//! an executable for Triune OS.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

use tisa::object::Object;
use tld::{Input, Stub, link_at, link_exec_with, link_library};

const USAGE: &str = "\
Usage: tld [--exec] [--uses SYMBOLS]... [--gc-sections] [--map FILE] [--debug-map FILE] [--text ADDRESS] [-o OUTPUT] OBJECT.tob...
       tld --library NAME [--symbols FILE] [--uses SYMBOLS]... --text ADDRESS [-o OUTPUT] OBJECT.tob...

Links TRIUNE-OBJECT 1 files (spec chapter 12) into a TRIUNE-IMAGE 1 file,
or with --exec into a TRIUNE executable for Triune OS, or with --library
into a shared library for such executables (spec §12.6).
Sections are placed in the order the objects are given.

Options:
  -x, --exec            write an executable: binary, with .rodata and .data
                        on pages of their own
  --library <NAME>      write the shared library NAME, which holds every
                        section and has no entry point
  --symbols <FILE>      with --library, write to FILE what --uses reads: the
                        library's name, stamp and symbols
  --uses <FILE>         link with the shared library whose symbols are in
                        FILE; may be given again, for each library
  --gc-sections         leave out the sections that the entry point cannot
                        reach (spec §12.4)
  --map <FILE>          write to FILE how many trytes each object and each
                        section takes, the largest first
  --debug-map <FILE>    write to FILE the address of every label and source
                        line, for a debugger (spec §12.8)
  -o, --output <FILE>   write the result to FILE instead of standard output
  --text <ADDRESS>      start .text at ADDRESS instead of 0h1000, for
                        example 0h2000 for a kernel of the full platform
  -h, --help            print this help
  -V, --version         print the version

Exit status: 0 success; 1 errors in the input; 64 usage error; 74 I/O error.";

const EXIT_INPUT: u8 = 1;
const EXIT_USAGE: u8 = 64;
const EXIT_IO: u8 = 74;

struct Options {
    inputs: Vec<String>,
    output: Option<String>,
    text: i128,
    exec: bool,
    gc: bool,
    map: Option<String>,
    debug_map: Option<String>,
    library: Option<String>,
    symbols: Option<String>,
    uses: Vec<String>,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let (mut inputs, mut output) = (Vec::new(), None);
    let mut text = tld::ORIGIN;
    let mut exec = false;
    let mut gc = false;
    let mut map = None;
    let mut debug_map = None;
    let (mut library, mut symbols, mut uses) = (None, None, Vec::new());
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("tld {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "-x" | "--exec" => exec = true,
            "--gc-sections" => gc = true,
            "--library" => library = Some(args.next().ok_or("--library needs a name")?),
            "--symbols" => symbols = Some(args.next().ok_or("--symbols needs a file name")?),
            "--uses" => uses.push(args.next().ok_or("--uses needs a file name")?),
            "--map" => map = Some(args.next().ok_or("--map needs a file name")?),
            "--debug-map" => {
                debug_map = Some(args.next().ok_or("--debug-map needs a file name")?);
            }
            "-o" | "--output" => output = Some(args.next().ok_or("-o needs a file name")?),
            "--text" => {
                let value = args.next().ok_or("--text needs an address")?;
                text = tisa::notation::parse_int(&value)
                    .map_err(|_| format!("--text: invalid address {value:?}"))?;
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ => inputs.push(arg),
        }
    }
    if inputs.is_empty() {
        return Err("no input given".into());
    }
    if library.is_some() && (exec || gc) {
        return Err("--library goes with neither --exec nor --gc-sections".into());
    }
    if symbols.is_some() && library.is_none() {
        return Err("--symbols is for --library".into());
    }
    if !uses.is_empty() && library.is_none() && !exec {
        return Err("--uses is for --exec and --library".into());
    }
    Ok(Some(Options {
        inputs,
        output,
        text,
        exec,
        gc,
        map,
        debug_map,
        library,
        symbols,
        uses,
    }))
}

fn run(options: &Options) -> Result<(), (u8, String)> {
    let mut inputs = Vec::new();
    for path in &options.inputs {
        let text = fs::read_to_string(path).map_err(|e| (EXIT_IO, format!("{path}: {e}")))?;
        let object = Object::parse(&text).map_err(|e| (EXIT_INPUT, format!("{path}: {e}")))?;
        inputs.push(Input {
            name: path.clone(),
            object,
        });
    }
    let mut stubs = Vec::new();
    for path in &options.uses {
        let text = fs::read_to_string(path).map_err(|e| (EXIT_IO, format!("{path}: {e}")))?;
        stubs.push(Stub::parse(&text).map_err(|e| (EXIT_INPUT, format!("{path}: {e}")))?);
    }
    let uses: Vec<&Stub> = stubs.iter().collect();
    if options.gc {
        inputs = tld::collect_with(&inputs, &uses);
    }
    if let Some(path) = &options.map {
        fs::write(path, tld::size_map(&inputs)).map_err(|e| (EXIT_IO, format!("{path}: {e}")))?;
    }
    let report = |errors: Vec<tld::LinkError>| {
        let lines: Vec<String> = errors.iter().map(|e| format!("error: {e}")).collect();
        (EXIT_INPUT, lines.join("\n"))
    };
    let write_map = |bases: &tld::Bases| match &options.debug_map {
        Some(path) => fs::write(path, tld::debug_map(&inputs, bases).to_string())
            .map_err(|e| (EXIT_IO, format!("{path}: {e}"))),
        None => Ok(()),
    };
    if options.exec || options.library.is_some() {
        write_map(&tld::layout_exec(&inputs, options.text).0)?;
        let file = if let Some(name) = &options.library {
            let lib = link_library(name, &inputs, options.text, &uses).map_err(report)?;
            if let Some(path) = &options.symbols {
                fs::write(path, lib.stub.to_string())
                    .map_err(|e| (EXIT_IO, format!("{path}: {e}")))?;
            }
            lib.file
        } else {
            link_exec_with(&inputs, options.text, &uses).map_err(report)?
        };
        let octets = file.to_octets();
        return match &options.output {
            Some(path) => fs::write(path, octets),
            None => std::io::stdout().lock().write_all(&octets),
        }
        .map_err(|e| {
            (
                EXIT_IO,
                format!("{}: {e}", options.output.as_deref().unwrap_or("-")),
            )
        });
    }
    let linked = link_at(&inputs, options.text).map_err(report)?;
    write_map(&linked.bases)?;
    let names: Vec<String> = options
        .inputs
        .iter()
        .map(|p| {
            Path::new(p)
                .file_name()
                .map_or(p.clone(), |n| n.to_string_lossy().into_owned())
        })
        .collect();
    let text = format!(
        "# Linked by tld from {}.\n{}",
        names.join(", "),
        linked.image
    );
    if let Some(path) = &options.output {
        fs::write(path, text).map_err(|e| (EXIT_IO, format!("{path}: {e}")))
    } else {
        print!("{text}");
        Ok(())
    }
}

fn main() -> ExitCode {
    match parse_args(env::args().skip(1)) {
        Ok(None) => ExitCode::SUCCESS,
        Ok(Some(options)) => match run(&options) {
            Ok(()) => ExitCode::SUCCESS,
            Err((code, message)) => {
                eprintln!("{message}");
                ExitCode::from(code)
            }
        },
        Err(message) => {
            eprintln!("tld: {message}\n\n{USAGE}");
            ExitCode::from(EXIT_USAGE)
        }
    }
}
