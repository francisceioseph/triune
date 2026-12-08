//! The `tas` command: assembles TRIUNE assembly into an image, or disassembles one.

use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

use tisa::image::Image;

const USAGE: &str = "\
Usage: tas [-o OUTPUT] SOURCE.s
       tas -d IMAGE

Assembles TRIUNE assembly (spec chapter 10) into a TRIUNE-IMAGE 1 file, or
disassembles an image into assembly that reassembles to the same image.

Options:
  -o, --output <FILE>   write the result to FILE instead of standard output
  -d, --disassemble     read an image and write assembly
  -h, --help            print this help
  -V, --version         print the version

Exit status: 0 success; 1 errors in the input; 64 usage error; 74 I/O error.";

const EXIT_INPUT: u8 = 1;
const EXIT_USAGE: u8 = 64;
const EXIT_IO: u8 = 74;

struct Options {
    input: String,
    output: Option<String>,
    disassemble: bool,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let (mut input, mut output, mut disassemble) = (None, None, false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("tas {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "-o" | "--output" => output = Some(args.next().ok_or("-o needs a file name")?),
            "-d" | "--disassemble" => disassemble = true,
            flag if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ if input.is_some() => return Err("more than one input given".into()),
            _ => input = Some(arg),
        }
    }
    let input = input.ok_or("no input given")?;
    Ok(Some(Options {
        input,
        output,
        disassemble,
    }))
}

fn run(options: &Options) -> Result<(), (u8, String)> {
    let io = |path: &str, e: std::io::Error| (EXIT_IO, format!("{path}: {e}"));
    let text = fs::read_to_string(&options.input).map_err(|e| io(&options.input, e))?;
    let name = Path::new(&options.input)
        .file_name()
        .map_or(options.input.clone(), |n| n.to_string_lossy().into_owned());
    let result = if options.disassemble {
        let image =
            Image::parse(&text).map_err(|e| (EXIT_INPUT, format!("{}: {e}", options.input)))?;
        tas::disassemble(&image, &name)
    } else {
        match tas::assemble(&text) {
            Ok(program) => program.image_text(&name),
            Err(errors) => {
                let messages: Vec<String> = errors
                    .iter()
                    .map(|d| match d.line {
                        Some(line) => format!("{}:{line}: error: {}", options.input, d.message),
                        None => format!("{}: error: {}", options.input, d.message),
                    })
                    .collect();
                return Err((EXIT_INPUT, messages.join("\n")));
            }
        }
    };
    if let Some(path) = &options.output {
        fs::write(path, result).map_err(|e| io(path, e))
    } else {
        print!("{result}");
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
            eprintln!("tas: {message}\n\n{USAGE}");
            ExitCode::from(EXIT_USAGE)
        }
    }
}
