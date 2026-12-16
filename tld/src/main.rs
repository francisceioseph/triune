//! The `tld` command: links TRIUNE objects into a program image, or into
//! an executable for Triune OS.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

use tisa::object::Object;
use tld::{Input, link_at, link_exec};

const USAGE: &str = "\
Usage: tld [--exec] [--gc-sections] [--map FILE] [--text ADDRESS] [-o OUTPUT] OBJECT.tob...

Links TRIUNE-OBJECT 1 files (spec chapter 12) into a TRIUNE-IMAGE 1 file,
or with --exec into a TRIUNE executable for Triune OS (spec §12.6).
Sections are placed in the order the objects are given.

Options:
  -x, --exec            write an executable: binary, with .data on a page
                        of its own after .rodata
  --gc-sections         leave out the sections that the entry point cannot
                        reach (spec §12.4)
  --map <FILE>          write to FILE how many trytes each object and each
                        section takes, the largest first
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
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let (mut inputs, mut output) = (Vec::new(), None);
    let mut text = tld::ORIGIN;
    let mut exec = false;
    let mut gc = false;
    let mut map = None;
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
            "--map" => map = Some(args.next().ok_or("--map needs a file name")?),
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
    Ok(Some(Options {
        inputs,
        output,
        text,
        exec,
        gc,
        map,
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
    if options.gc {
        inputs = tld::collect(&inputs);
    }
    if let Some(path) = &options.map {
        fs::write(path, tld::size_map(&inputs)).map_err(|e| (EXIT_IO, format!("{path}: {e}")))?;
    }
    let report = |errors: Vec<tld::LinkError>| {
        let lines: Vec<String> = errors.iter().map(|e| format!("error: {e}")).collect();
        (EXIT_INPUT, lines.join("\n"))
    };
    if options.exec {
        let octets = link_exec(&inputs, options.text)
            .map_err(report)?
            .to_octets();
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
