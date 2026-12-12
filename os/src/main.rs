//! The `tos` command: builds Triune OS into a directory, ready for TVM, and
//! with `run`, boots it there on TVM with the session in the terminal.

use std::io::{self, IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::{env, fs};

use tvm::device::{Disk, HostInput};
use tvm::image::Image;
use tvm::machine::{Config, Stop};
use tvm::platform::System;

const USAGE: &str = "\
Usage: tos [DIR]
       tos run [--fresh] [--epoch SECONDS] [--no-realtime] [--ram TRYTES] [DIR]

Builds Triune OS (ADR-0028) into DIR, by default os/build: the firmware
(firmware.tim), the kernel (kernel.tim) and the system disk (disk.img).

tos run builds the firmware and the kernel the same way, then boots the
system on TVM, with the console in this terminal. It keeps the disk of
an earlier run, so that files outlive a boot; --fresh builds it again,
as does a disk of an older format, with a warning.
The shell's exit, or Ctrl-D on an empty line, stops the machine, and tos
exits with its status. The machine's clock follows this computer's, and
the console shows the size of this terminal.

Options of run:
  --fresh            build a new disk.img even if one exists
  --epoch <SECONDS>  the clock's time at reset, in seconds since 1970
                     [default: the host's time]
  --no-realtime      let the clock count instructions, as tests do, instead
                     of following this computer's clock
  --ram <TRYTES>     RAM size, a multiple of 19683 [default: 14348907]";

/// The status for a usage error, as `tvm` uses.
const USAGE_ERROR: u8 = 64;

/// The host's time, in seconds since 1970.
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// What `run` was asked for.
struct RunOptions {
    dir: PathBuf,
    fresh: bool,
    epoch: i64,
    realtime: bool,
    config: Config,
}

fn parse_run(args: &[String]) -> Result<RunOptions, String> {
    let mut options = RunOptions {
        dir: tos::os_dir().join("build"),
        fresh: false,
        epoch: now(),
        realtime: true,
        config: Config::default(),
    };
    let mut dir = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = |flag: &str| {
            args.next()
                .and_then(|v| v.parse::<i64>().ok())
                .ok_or_else(|| format!("{flag} needs a number"))
        };
        match arg.as_str() {
            "--fresh" => options.fresh = true,
            "--no-realtime" => options.realtime = false,
            "--epoch" => options.epoch = value("--epoch")?,
            "--ram" => {
                let ram = value("--ram")?;
                options.config.ram_size =
                    usize::try_from(ram).map_err(|_| format!("--ram: invalid value {ram}"))?;
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ if dir.is_some() => return Err("too many arguments".into()),
            _ => dir = Some(PathBuf::from(arg)),
        }
    }
    if let Some(dir) = dir {
        options.dir = dir;
    }
    Ok(options)
}

/// Builds the firmware, the kernel and, unless one is kept, the disk into
/// `out`, stamping the disk's files with `seconds`.
fn build(out: &Path, fresh: bool, seconds: i64) -> Result<(Image, Image), Vec<String>> {
    let firmware = tos::firmware()?;
    let kernel = tos::kernel()?;
    let io = |e: io::Error| vec![format!("{}: {e}", out.display())];
    fs::create_dir_all(out).map_err(io)?;
    fs::write(out.join("firmware.tim"), firmware.to_string()).map_err(io)?;
    fs::write(out.join("kernel.tim"), kernel.to_string()).map_err(io)?;
    let path = out.join("disk.img");
    let current = fs::File::open(&path).is_ok_and(|mut f| {
        let mut start = vec![0; tos::mkfs::MAGIC_END];
        f.read_exact(&mut start).is_ok() && tos::mkfs::holds_this_format(&start)
    });
    if !fresh && path.exists() && !current {
        eprintln!(
            "tos: {} is not a disk of this version of Triune OS; building a new one",
            path.display()
        );
    }
    if fresh || !current {
        let disk = tos::system_disk_at(seconds)?;
        fs::write(out.join("disk.img"), disk).map_err(io)?;
    }
    Ok((firmware, kernel))
}

/// The terminal's settings, as `stty -g` gives them, if standard input is
/// a terminal that `stty` can set: kept to be restored after the session.
fn raw_terminal() -> Option<String> {
    if !io::stdin().is_terminal() {
        return None;
    }
    let saved = Command::new("stty")
        .arg("-g")
        .stdin(Stdio::inherit())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    // The kernel's console echoes and edits lines itself, as its termios
    // says, and Ctrl-C, Ctrl-\, Ctrl-S, Ctrl-Q, Ctrl-V and a carriage
    // return must reach it as typed: the terminal passes every key on as it
    // comes. Output processing stays, so a new line starts a line.
    let set = Command::new("stty")
        .args([
            "-icanon", "-echo", "-isig", "-icrnl", "-ixon", "-iexten", "min", "1",
        ])
        .stdin(Stdio::inherit())
        .status()
        .ok()?;
    set.success()
        .then(|| String::from_utf8_lossy(&saved.stdout).trim().to_owned())
}

fn restore_terminal(saved: Option<String>) {
    if let Some(settings) = saved {
        let _ = Command::new("stty")
            .arg(settings)
            .stdin(Stdio::inherit())
            .status();
    }
}

/// Builds and boots the system; returns the machine's exit status.
fn run(options: &RunOptions) -> Result<u8, Vec<String>> {
    let (firmware, kernel) = build(&options.dir, options.fresh, options.epoch)?;
    let path = options.dir.join("disk.img");
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|e| vec![format!("{}: {e}", path.display())])?;
    let disk = Disk::new(Box::new(file)).map_err(|e| vec![format!("{}: {e}", path.display())])?;
    let mut system = System::boot(
        options.config,
        &firmware,
        Some(&kernel),
        HostInput::spawn(io::stdin()),
        io::stdout(),
    )
    .map_err(|e| vec![e.to_string()])?;
    system.attach_disk(disk);
    let epoch = tisa::Word::new(options.epoch.into())
        .ok_or_else(|| vec![format!("--epoch: {} is not a word", options.epoch)])?;
    system.set_epoch(epoch);
    system.set_realtime(options.realtime);
    tvm::device::follow_terminal_size(&system.window_size());
    let saved = raw_terminal();
    let stop = system.run(None);
    restore_terminal(saved);
    match stop {
        Ok(Stop::Exit(status)) => Ok(status),
        Ok(other) => Err(vec![format!("the machine stopped: {other:?}")]),
        Err(e) => Err(vec![format!("I/O error: {e}")]),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if args.first().is_some_and(|a| a == "run") {
        let options = match parse_run(&args[1..]) {
            Ok(options) => options,
            Err(e) => {
                eprintln!("tos: {e}\n\n{USAGE}");
                return ExitCode::from(USAGE_ERROR);
            }
        };
        return match run(&options) {
            Ok(status) => ExitCode::from(status),
            Err(errors) => {
                for e in errors {
                    eprintln!("tos: {e}");
                }
                ExitCode::FAILURE
            }
        };
    }
    if args.len() > 1 {
        eprintln!("tos: too many arguments\n\n{USAGE}");
        return ExitCode::from(USAGE_ERROR);
    }
    let out = args
        .first()
        .map_or_else(|| tos::os_dir().join("build"), Into::into);
    match build(&out, true, now()) {
        Ok(_) => {
            let d = out.display();
            println!("built {d}/firmware.tim, {d}/kernel.tim and {d}/disk.img");
            println!(
                "run:  tos run {d}, or tvm --firmware {d}/firmware.tim --disk {d}/disk.img {d}/kernel.tim"
            );
            ExitCode::SUCCESS
        }
        Err(errors) => {
            for e in errors {
                eprintln!("{e}");
            }
            ExitCode::FAILURE
        }
    }
}
