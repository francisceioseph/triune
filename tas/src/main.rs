//! The `tas` command: assembles TRIUNE assembly into an image or an object,
//! or disassembles an image.

use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

use tisa::image::Image;

const USAGE: &str = "\
Usage: tas [-c [-g]] [--text ADDRESS] [-o OUTPUT] SOURCE.s
       tas -d IMAGE

Assembles TRIUNE assembly (spec chapter 10) into a TRIUNE-IMAGE 1 file, or
with -c into a TRIUNE-OBJECT 1 file for the linker tld (spec chapter 12).
With -d, disassembles an image into assembly that reassembles to the same
memory contents.

Options:
  -c, --compile         write an object instead of an image
  -g, --debug           with -c, write the source line of each instruction
                        into the object, for a debugger
  --text <ADDRESS>      start .text at ADDRESS instead of 0h1000, for
                        example 0h2000 for a kernel of the full platform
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
    object: bool,
    debug: bool,
    text: i128,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let (mut input, mut output, mut disassemble, mut object) = (None, None, false, false);
    let mut debug = false;
    let mut text = i128::from(tas::ORIGIN);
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
            "-c" | "--compile" => object = true,
            "-g" | "--debug" => debug = true,
            "--text" => {
                let value = args.next().ok_or("--text needs an address")?;
                text = tisa::notation::parse_int(&value)
                    .map_err(|_| format!("--text: invalid address {value:?}"))?;
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ if input.is_some() => return Err("more than one input given".into()),
            _ => input = Some(arg),
        }
    }
    let input = input.ok_or("no input given")?;
    if disassemble && object {
        return Err("-c and -d cannot be used together".into());
    }
    if debug && !object {
        return Err("-g is for -c".into());
    }
    Ok(Some(Options {
        input,
        output,
        disassemble,
        object,
        debug,
        text,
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
        let dir = Path::new(&options.input).parent().unwrap_or(Path::new(""));
        let read = |p: &Path| fs::read_to_string(p);
        let result = if options.object {
            let made = if options.debug {
                tas::assemble_object_debug(&text, &options.input, dir)
            } else {
                tas::assemble_object(&text, dir)
            };
            made.map(|o| o.to_text(&format!("Assembled by tas from {name}.")))
        } else {
            tas::assemble_at(&text, dir, &read, options.text)
                .map(|program| program.image_text(&name))
        };
        result.map_err(|errors| {
            let messages: Vec<String> = errors
                .iter()
                .map(|d| {
                    let file = d.file.as_deref().unwrap_or(&options.input);
                    match d.line {
                        Some(line) => format!("{file}:{line}: error: {}", d.message),
                        None => format!("{file}: error: {}", d.message),
                    }
                })
                .collect();
            (EXIT_INPUT, messages.join("\n"))
        })?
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
