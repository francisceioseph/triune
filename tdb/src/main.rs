//! The `tdb` command.

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs};

use tdb::debugger::{Debugger, HELP};
use tdb::session::Session;
use tdb::view::Maps;
use tisa::Word;
use tisa::image::Image;
use tisa::notation::parse_int;

const USAGE: &str = "\
Usage: tdb [--harts N] [--epoch SECONDS] [DIR]

Runs the Triune OS that tos built in DIR, by default os/build, and goes to any
moment of the run, before or after (ADR-0120). The commands come from standard
input; the machine's console is typed at with the command type. The disk image
in DIR does not change.

Options:
  --harts <N>        how many harts the machine has, 1 to 9 [default: 1]
  --epoch <SECONDS>  the clock's time at reset, in seconds since 1970 [default: 0]
  -h, --help         print this help, with the commands";

const EXIT_USAGE: u8 = 64;

struct Options {
    dir: PathBuf,
    harts: usize,
    epoch: Word,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options = Options {
        dir: "os/build".into(),
        harts: 1,
        epoch: Word::ZERO,
    };
    let mut dir = None;
    while let Some(arg) = args.next() {
        let mut number = || {
            let text = args.next().ok_or_else(|| format!("{arg} needs a number"))?;
            parse_int(&text).map_err(|_| format!("{arg}: {text:?} is not a number"))
        };
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--harts" => {
                options.harts = usize::try_from(number()?)
                    .ok()
                    .filter(|n| (1..=9).contains(n))
                    .ok_or("--harts goes from 1 to 9")?;
            }
            "--epoch" => {
                options.epoch = Word::new(number()?).ok_or("--epoch is not a word")?;
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ if dir.is_some() => return Err("more than one directory given".into()),
            _ => dir = Some(PathBuf::from(&arg)),
        }
    }
    if let Some(dir) = dir {
        options.dir = dir;
    }
    Ok(Some(options))
}

fn open(options: &Options) -> Result<Debugger, String> {
    let read = |name: &str| {
        let path = options.dir.join(name);
        fs::read(&path).map_err(|e| {
            format!(
                "{}: {e}; `tos {}` builds it",
                path.display(),
                options.dir.display()
            )
        })
    };
    let image = |name: &str| {
        let text = String::from_utf8(read(name)?).map_err(|e| format!("{name}: {e}"))?;
        Image::parse(&text).map_err(|e| format!("{name}: {e}"))
    };
    let (firmware, kernel) = (image("firmware.tim")?, image("kernel.tim")?);
    let disk = read("disk.img")?;
    let maps = Maps::open(Path::new(&options.dir.join("maps")))?;
    let session = Session::start(&firmware, &kernel, &disk, options.harts, options.epoch)
        .map_err(|e| e.to_string())?;
    Ok(Debugger::new(session, maps))
}

fn run(debugger: &mut Debugger) -> io::Result<()> {
    let person = io::stdin().is_terminal();
    let mut lines = io::stdin().lock().lines();
    let mut out = io::stdout().lock();
    loop {
        write!(out, "(tdb) ")?;
        out.flush()?;
        let Some(line) = lines.next() else {
            writeln!(out)?;
            return Ok(());
        };
        let line = line?;
        if !person {
            // So that what is written reads as a session.
            writeln!(out, "{line}")?;
        }
        let Some(text) = debugger.command(&line) else {
            return Ok(());
        };
        out.write_all(text.as_bytes())?;
    }
}

fn main() -> ExitCode {
    let options = match parse_args(env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => {
            println!("{USAGE}\n\n{HELP}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("tdb: {e}\n\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let mut debugger = match open(&options) {
        Ok(debugger) => debugger,
        Err(e) => {
            eprintln!("tdb: {e}");
            return ExitCode::FAILURE;
        }
    };
    match run(&mut debugger) {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => {
            eprintln!("tdb: {e}");
            ExitCode::FAILURE
        }
        _ => ExitCode::SUCCESS,
    }
}
