//! The `tld` command: links TRIUNE objects into a program image.

use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

use tisa::object::Object;
use tld::{Input, link};

const USAGE: &str = "\
Usage: tld [-o OUTPUT] OBJECT.tob...

Links TRIUNE-OBJECT 1 files (spec chapter 12) into a TRIUNE-IMAGE 1 file.
Sections are placed in the order the objects are given.

Options:
  -o, --output <FILE>   write the image to FILE instead of standard output
  -h, --help            print this help
  -V, --version         print the version

Exit status: 0 success; 1 errors in the input; 64 usage error; 74 I/O error.";

const EXIT_INPUT: u8 = 1;
const EXIT_USAGE: u8 = 64;
const EXIT_IO: u8 = 74;

struct Options {
    inputs: Vec<String>,
    output: Option<String>,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let (mut inputs, mut output) = (Vec::new(), None);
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
            "-o" | "--output" => output = Some(args.next().ok_or("-o needs a file name")?),
            flag if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ => inputs.push(arg),
        }
    }
    if inputs.is_empty() {
        return Err("no input given".into());
    }
    Ok(Some(Options { inputs, output }))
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
    let linked = link(&inputs).map_err(|errors| {
        let lines: Vec<String> = errors.iter().map(|e| format!("error: {e}")).collect();
        (EXIT_INPUT, lines.join("\n"))
    })?;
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
