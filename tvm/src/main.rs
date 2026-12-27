//! The `tvm` command: runs a TRIUNE image in the minimal environment, or
//! firmware and a kernel on the full platform.

use std::io;
use std::process::ExitCode;
use std::{env, fs};

use tisa::notation::{Hept, parse_int};
use tvm::bus::Bus;
use tvm::device::{Disk, HostInput, Input, MAX_HARTS};
use tvm::env::{Environment, MinimalEnv};
use tvm::hart::Hart;
use tvm::image::Image;
use tvm::machine::{Config, Machine, Stop};
use tvm::platform::System;

/// Exit statuses of TVM itself, from BSD's `sysexits.h`. A program's own
/// `exit` status is passed through unchanged.
mod status {
    pub const USAGE: u8 = 64;
    pub const BAD_IMAGE: u8 = 65;
    pub const TRAP: u8 = 70;
    pub const IO: u8 = 74;
    pub const STEP_LIMIT: u8 = 75;
}

const USAGE: &str = "\
Usage: tvm [OPTIONS] <IMAGE>
       tvm [OPTIONS] --firmware <FIRMWARE> [--disk <FILE>] [KERNEL]

Runs a TRIUNE-IMAGE 1 program in the minimal environment (spec chapter 9).
With --firmware, runs the full platform instead: the firmware starts in
mode M, the kernel image (if any) is loaded at 0h2000, and the console
reads standard input and writes standard output. A disk image is a file
of 4374-octet blocks; the machine's writes reach it at once.

Options:
  --firmware <FILE>  run the full platform with this firmware image
  --disk <FILE>      attach this disk image to the full platform
  --disk-latency <N> let each transfer of the disk take N ticks of the timer,
                     instead of none
  --cable <DIR>      join the full platform to those that name the same folder
                     (ADR-0116); the first is station 1, the next 2
  --epoch <SECONDS>  the real-time clock's time at reset, in seconds since
                     1970 [default: the host's time]
  --realtime         TIME follows the host's clock, and WFI waits for real
                     [default: TIME counts instructions]
  --harts <N>        how many harts the full platform has, 1 to 9 [default: 1]
  --ram <TRYTES>     RAM size, a multiple of 19683 [default: 14348907]
  --max-steps <N>    stop after N instructions
  --trace            print each instruction to standard error before it runs
  -h, --help         print this help
  -V, --version      print the version

Numbers may be decimal, 0t (balanced ternary) or 0h (heptavintimal).

Exit status: the program's exit status; 64 usage error; 65 invalid image;
70 exception; 74 I/O error; 75 step limit reached.";

struct Options {
    image: Option<String>,
    firmware: Option<String>,
    disk: Option<String>,
    disk_latency: u32,
    cable: Option<String>,
    epoch: Option<i64>,
    realtime: bool,
    harts: usize,
    config: Config,
    max_steps: Option<u64>,
    trace: bool,
}

enum Command {
    Run(Options),
    Help,
    Version,
}

fn number<T: TryFrom<i128>>(flag: &str, value: Option<String>) -> Result<T, String> {
    let value = value.ok_or_else(|| format!("{flag} needs a value"))?;
    parse_int(&value)
        .ok()
        .and_then(|v| T::try_from(v).ok())
        .ok_or_else(|| format!("{flag}: invalid value {value:?}"))
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut image = None;
    let mut firmware = None;
    let mut disk = None;
    let mut disk_latency = 0;
    let mut cable = None;
    let mut epoch = None;
    let mut realtime = false;
    let mut harts = 1;
    let mut config = Config::default();
    let mut max_steps = None;
    let mut trace = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--ram" => config.ram_size = number("--ram", args.next())?,
            "--max-steps" => max_steps = Some(number("--max-steps", args.next())?),
            "--trace" => trace = true,
            "--firmware" => firmware = Some(args.next().ok_or("--firmware needs a value")?),
            "--disk" => disk = Some(args.next().ok_or("--disk needs a value")?),
            "--disk-latency" => disk_latency = number("--disk-latency", args.next())?,
            "--cable" => cable = Some(args.next().ok_or("--cable needs a value")?),
            "--epoch" => epoch = Some(number("--epoch", args.next())?),
            "--realtime" => realtime = true,
            "--harts" => harts = number("--harts", args.next())?,
            flag if flag.starts_with('-') && flag != "-" => {
                return Err(format!("unknown option {flag}"));
            }
            _ if image.is_some() => return Err("more than one image given".into()),
            _ => image = Some(arg),
        }
    }
    if image.is_none() && firmware.is_none() {
        return Err("no image given".into());
    }
    if disk.is_some() && firmware.is_none() {
        return Err("--disk needs --firmware".into());
    }
    if cable.is_some() && firmware.is_none() {
        return Err("--cable needs --firmware".into());
    }
    if epoch.is_some() && firmware.is_none() {
        return Err("--epoch needs --firmware".into());
    }
    if !(1..=MAX_HARTS).contains(&harts) {
        return Err(format!("--harts: a machine has 1 to {MAX_HARTS} harts"));
    }
    if harts > 1 && firmware.is_none() {
        return Err("--harts needs --firmware".into());
    }
    if realtime && firmware.is_none() {
        return Err("--realtime needs --firmware".into());
    }
    Ok(Command::Run(Options {
        image,
        firmware,
        disk,
        disk_latency,
        cable,
        epoch,
        realtime,
        harts,
        config,
        max_steps,
        trace,
    }))
}

/// What the command needs from either platform.
trait Runner {
    fn hart(&self) -> &Hart;
    fn bus(&self) -> &impl Bus;
    fn steps(&self) -> u64;
    fn step(&mut self) -> io::Result<Option<Stop>>;
    fn run(&mut self, limit: Option<u64>) -> io::Result<Stop>;
}

impl<E: Environment> Runner for Machine<E> {
    fn hart(&self) -> &Hart {
        Machine::hart(self)
    }
    fn bus(&self) -> &impl Bus {
        self.ram()
    }
    fn steps(&self) -> u64 {
        Machine::steps(self)
    }
    fn step(&mut self) -> io::Result<Option<Stop>> {
        Machine::step(self)
    }
    fn run(&mut self, limit: Option<u64>) -> io::Result<Stop> {
        Machine::run(self, limit)
    }
}

impl<R: Input, W: io::Write> Runner for System<R, W> {
    fn hart(&self) -> &Hart {
        System::hart(self)
    }
    fn bus(&self) -> &impl Bus {
        self.board()
    }
    fn steps(&self) -> u64 {
        System::steps(self)
    }
    fn step(&mut self) -> io::Result<Option<Stop>> {
        System::step(self)
    }
    fn run(&mut self, limit: Option<u64>) -> io::Result<Stop> {
        System::run(self, limit)
    }
}

fn read_image(path: &str) -> Result<Image, (u8, String)> {
    let text = fs::read_to_string(path).map_err(|e| (status::IO, format!("{path}: {e}")))?;
    Image::parse(&text).map_err(|e| (status::BAD_IMAGE, format!("{path}: {e}")))
}

fn run(options: &Options) -> Result<ExitCode, (u8, String)> {
    let bad = |e: &dyn std::fmt::Display| (status::BAD_IMAGE, e.to_string());
    if let Some(firmware) = &options.firmware {
        let fw = read_image(firmware)?;
        let kernel = options.image.as_deref().map(read_image).transpose()?;
        let mut system = System::boot(
            options.config,
            &fw,
            kernel.as_ref(),
            HostInput::spawn(io::stdin()),
            io::stdout().lock(),
        )
        .map_err(|e| bad(&e))?;
        let epoch = options.epoch.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
        });
        let epoch = tisa::Word::new(epoch.into())
            .ok_or((status::USAGE, format!("--epoch: {epoch} is not a word")))?;
        system.set_epoch(epoch);
        system.set_harts(options.harts);
        system.set_realtime(options.realtime);
        tvm::device::follow_terminal_size(&system.window_size());
        if let Some(path) = &options.disk {
            let file = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)
                .map_err(|e| (status::IO, format!("{path}: {e}")))?;
            let mut disk = Disk::new(Box::new(file))
                .map_err(|e| (status::BAD_IMAGE, format!("{path}: {e}")))?;
            disk.set_latency(options.disk_latency);
            system.attach_disk(disk);
        }
        if let Some(path) = &options.cable {
            let card = tvm::network::join_folder(path.as_ref())
                .map_err(|e| (status::IO, format!("--cable {path}: {e}")))?;
            system.attach_network(card);
        }
        drive(system, options)
    } else {
        let path = options.image.as_deref().expect("checked by parse_args");
        let image = read_image(path)?;
        let machine = Machine::boot(options.config, &image, MinimalEnv::stdio())
            .map_err(|e| (status::BAD_IMAGE, format!("{path}: {e}")))?;
        drive(machine, options)
    }
}

fn drive(mut machine: impl Runner, options: &Options) -> Result<ExitCode, (u8, String)> {
    let io_error = |e: io::Error| (status::IO, format!("I/O error: {e}"));
    let stop = if options.trace {
        loop {
            if options
                .max_steps
                .is_some_and(|limit| machine.steps() >= limit)
            {
                break Stop::StepLimit;
            }
            let pc = machine.hart().pc();
            if let Ok((word, inst)) = machine.hart().fetch(machine.bus()) {
                eprintln!("{pc:>14}  {:<12} {inst}", Hept(word.into()).to_string());
            }
            if let Some(stop) = machine.step().map_err(io_error)? {
                break stop;
            }
        }
    } else {
        machine.run(options.max_steps).map_err(io_error)?
    };

    match stop {
        Stop::Exit(code) => Ok(ExitCode::from(code)),
        Stop::Trap(trap) => Err((status::TRAP, format!("{trap}\n{:?}", machine.hart().regs))),
        Stop::StepLimit => Err((
            status::STEP_LIMIT,
            format!("stopped after {} instructions", machine.steps()),
        )),
    }
}

fn main() -> ExitCode {
    let command = match parse_args(env::args().skip(1)) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("tvm: {message}\n\n{USAGE}");
            return ExitCode::from(status::USAGE);
        }
    };
    match command {
        Command::Help => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Command::Version => {
            println!("tvm {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Command::Run(options) => run(&options).unwrap_or_else(|(code, message)| {
            eprintln!("tvm: {message}");
            ExitCode::from(code)
        }),
    }
}
