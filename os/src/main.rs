//! The `tos` command: builds Triune OS into a directory, ready for TVM, and
//! with `run`, boots it there on TVM with the session in the terminal.

use std::io::{self, IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use tdisplay::{Event, Window};
use tvm::device::{Disk, HostInput, MAX_HARTS};
use tvm::image::Image;
use tvm::machine::{Config, Stop};
use tvm::platform::System;
use tvm::screen::{HEIGHT_PIXELS, Picture, PointerEvent, WIDTH_PIXELS};

const USAGE: &str = "\
Usage: tos [DIR]
       tos run [--fresh] [--display [--shell]] [--epoch SECONDS] [--no-realtime]
               [--disk-latency TICKS] [--harts N] [--ram TRYTES]
               [--cable FOLDER] [DIR]
       tos fsck IMAGE

Builds Triune OS (ADR-0028) into DIR, by default os/build: the firmware
(firmware.tim), the kernel (kernel.tim) and the system disk (disk.img).
The names and source lines of all of them are in maps/, for a debugger.

tos run builds the firmware and the kernel the same way, then boots the
system on TVM, with the console in this terminal. It keeps the disk of
an earlier run, so that files outlive a boot; --fresh builds it again,
as does a disk of an older format, with a warning.
The shell's exit, or Ctrl-D on an empty line, stops the machine, and tos
exits with its status. The machine's clock follows this computer's, and
the console shows the size of this terminal.

tos fsck says what is wrong with the file system of a disk image, and
changes nothing. What the journal holds counts as done, as it will be at
the next boot.

Options of run:
  --fresh            build a new disk.img even if one exists
  --display          show the machine's screen in a window of the X server
                     of $DISPLAY, with the Workspace in it, whose Log Out
                     stops the machine; the window's keys reach the console,
                     and closing it stops the machine too
  --shell            with --display, start in the shell instead
  --epoch <SECONDS>  the clock's time at reset, in seconds since 1970
                     [default: the host's time]
  --no-realtime      let the clock count instructions, as tests do, instead
                     of following this computer's clock
  --disk-latency <TICKS>
                     how long a transfer of the disk takes, in microseconds
                     [default: 100]
  --harts <N>        how many harts the machine has, 1 to 9 (ADR-0113)
                     [default: 3]
  --cable <FOLDER>   join the machines that name the same folder (ADR-0116),
                     each with a DIR of its own
  --ram <TRYTES>     RAM size, a multiple of 19683 [default: 14348907]";

/// The status for a usage error, as `tvm` uses.
const USAGE_ERROR: u8 = 64;

/// The host's time, in seconds since 1970.
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// Whether a window shows the machine's screen, and what starts in it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Display {
    None,
    Workspace,
    Shell,
}

/// What `run` was asked for.
struct RunOptions {
    dir: PathBuf,
    fresh: bool,
    epoch: i64,
    realtime: bool,
    disk_latency: u32,
    harts: usize,
    cable: Option<PathBuf>,
    display: Display,
    config: Config,
}

fn parse_run(args: &[String]) -> Result<RunOptions, String> {
    let mut options = RunOptions {
        dir: tos::os_dir().join("build"),
        fresh: false,
        epoch: now(),
        realtime: true,
        disk_latency: 100,
        harts: 3,
        cable: None,
        display: Display::None,
        config: Config::default(),
    };
    let mut dir = None;
    let (mut display, mut shell) = (false, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--cable" {
            let folder = args.next().ok_or("--cable needs a folder")?;
            options.cable = Some(PathBuf::from(folder));
            continue;
        }
        let mut value = |flag: &str| {
            args.next()
                .and_then(|v| v.parse::<i64>().ok())
                .ok_or_else(|| format!("{flag} needs a number"))
        };
        match arg.as_str() {
            "--fresh" => options.fresh = true,
            "--no-realtime" => options.realtime = false,
            "--display" => display = true,
            "--shell" => shell = true,
            "--epoch" => options.epoch = value("--epoch")?,
            "--disk-latency" => {
                let ticks = value("--disk-latency")?;
                options.disk_latency = u32::try_from(ticks)
                    .map_err(|_| format!("--disk-latency: invalid value {ticks}"))?;
            }
            "--harts" => {
                options.harts = usize::try_from(value("--harts")?)
                    .ok()
                    .filter(|n| (1..=MAX_HARTS).contains(n))
                    .ok_or_else(|| format!("--harts: a machine has 1 to {MAX_HARTS} harts"))?;
            }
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
    options.display = match (display, shell) {
        (true, false) => Display::Workspace,
        (true, true) => Display::Shell,
        (false, false) => Display::None,
        (false, true) => return Err("--shell is for --display".into()),
    };
    Ok(options)
}

/// Builds the firmware, the kernel and, unless one is kept, the disk into
/// `out`, stamping the disk's files with `seconds`.
fn build(out: &Path, fresh: bool, seconds: i64) -> Result<(Image, Image), Vec<String>> {
    let firmware = tos::firmware()?;
    let (kernel, kernel_map) = tos::kernel_with_map()?;
    let io = |e: io::Error| vec![format!("{}: {e}", out.display())];
    fs::create_dir_all(out).map_err(io)?;
    fs::write(out.join("firmware.tim"), firmware.to_string()).map_err(io)?;
    fs::write(out.join("kernel.tim"), kernel.to_string()).map_err(io)?;
    let maps = out.join("maps");
    let write_map = |path: &str, map: &tisa::map::Map| {
        let path = maps.join(format!("{}.map", path.trim_start_matches('/')));
        fs::create_dir_all(path.parent().expect("it is in maps/"))
            .and_then(|()| fs::write(&path, map.to_string()))
            .map_err(io)
    };
    write_map("kernel", &kernel_map)?;
    let path = out.join("disk.img");
    let blocks = fs::File::open(&path).ok().and_then(|mut f| {
        let mut start = vec![0; tos::mkfs::SIZE_END];
        f.read_exact(&mut start).ok()?;
        tos::mkfs::blocks_of(&start)
    });
    let current = blocks.is_some();
    if let Some(blocks) = blocks.filter(|&b| !fresh && b < tos::DISK_BLOCKS) {
        eprintln!(
            "tos: {} has {blocks} blocks, and new disks have {}; --fresh builds a new one, \
             without the files kept in this one",
            path.display(),
            tos::DISK_BLOCKS
        );
    }
    if !fresh && path.exists() && !current {
        // It may hold the user's files, which an earlier version can read.
        let kept = (1..1000)
            .map(|n| out.join(format!("disk.old{n}.img")))
            .find(|p| !p.exists())
            .ok_or_else(|| vec![format!("{}: too many old disks", out.display())])?;
        fs::rename(&path, &kept).map_err(io)?;
        eprintln!(
            "tos: {} is not a disk of this version of Triune OS; building a new one, \
             and keeping it as {}",
            path.display(),
            kept.display()
        );
    }
    if fresh || !current {
        let (disk, programs) = tos::system_disk_with_maps(seconds)?;
        fs::write(out.join("disk.img"), disk).map_err(io)?;
        for (path, map) in &programs {
            write_map(path, map)?;
        }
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

/// Keeps a second machine from `dir`, whose disk both would write: as long as the
/// result lives, others are refused. A host that has no such sockets, or a name
/// too long for one, is not protected.
fn claim(dir: &Path) -> Result<Option<tvm::network::Claim>, Vec<String>> {
    fs::create_dir_all(dir).map_err(|e| vec![format!("{}: {e}", dir.display())])?;
    match tvm::network::Claim::new(&dir.join("running")) {
        Ok(claim) => Ok(Some(claim)),
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => Err(vec![format!(
            "a machine runs in {}: give this one a DIR of its own",
            dir.display()
        )]),
        Err(_) => Ok(None),
    }
}

/// Builds and boots the system; returns the machine's exit status.
fn run(options: &RunOptions) -> Result<u8, Vec<String>> {
    let _mine = claim(&options.dir)?;
    let (firmware, kernel) = build(&options.dir, options.fresh, options.epoch)?;
    let path = options.dir.join("disk.img");
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|e| vec![format!("{}: {e}", path.display())])?;
    let mut disk =
        Disk::new(Box::new(file)).map_err(|e| vec![format!("{}: {e}", path.display())])?;
    disk.set_latency(options.disk_latency);
    let window = if options.display == Display::None {
        None
    } else {
        let size = |v: i64| u16::try_from(v).expect("the screen's size fits");
        let (window, events) = Window::open("TRIUNE", size(WIDTH_PIXELS), size(HEIGHT_PIXELS))
            .map_err(|e| vec![format!("--display: {e}")])?;
        Some((window, events))
    };
    let (keys, input) = HostInput::channel();
    if options.display == Display::Workspace {
        // The session is the Workspace: Log Out ends the shell too, and with
        // it the machine. Where the Workspace fails, the shell stays, and the
        // terminal shows why (ADR-0067).
        let _ = keys.send(Ok(tos::WORKSPACE_SESSION.as_bytes().to_vec()));
    }
    HostInput::feed(io::stdin(), keys.clone());
    let mut system = System::boot(
        options.config,
        &firmware,
        Some(&kernel),
        input,
        io::stdout(),
    )
    .map_err(|e| vec![e.to_string()])?;
    system.attach_disk(disk);
    if let Some(folder) = &options.cable {
        let card = tvm::network::join_folder(folder)
            .map_err(|e| vec![format!("--cable {}: {e}", folder.display())])?;
        system.attach_network(card);
    }
    let epoch = tisa::Word::new(options.epoch.into())
        .ok_or_else(|| vec![format!("--epoch: {} is not a word", options.epoch)])?;
    system.set_epoch(epoch);
    system.set_harts(options.harts);
    system.set_realtime(options.realtime);
    tvm::device::follow_terminal_size(&system.window_size());
    let saved = raw_terminal();
    let stop = if let Some((window, events)) = window {
        run_with_window(&mut system, window, events, keys)
    } else {
        drop(keys);
        system.run(None)
    };
    restore_terminal(saved);
    match stop {
        Ok(Stop::Exit(status)) => Ok(status),
        Ok(Stop::StepLimit) => {
            eprintln!("tos: the window was closed");
            Ok(0)
        }
        Ok(other) => Err(vec![format!("the machine stopped: {other:?}")]),
        Err(e) => Err(vec![format!("I/O error: {e}")]),
    }
}

/// How often the machine shows its screen in the window.
const FRAME: Duration = Duration::from_millis(16);

/// What the machine's thread and the window's two threads share.
#[derive(Default)]
struct Shared {
    next: Mutex<Next>,
    /// Told when `next` changes.
    changed: Condvar,
    /// Whether the window is gone.
    closed: AtomicBool,
}

/// What the window is to show next.
#[derive(Default)]
struct Next {
    /// The latest picture, until it is shown.
    picture: Option<Picture>,
    /// Whether the window lost what it showed.
    exposed: bool,
}

impl Shared {
    /// Changes what to show next, and wakes the thread that paints.
    fn change(&self, f: impl FnOnce(&mut Next)) {
        f(&mut self.next.lock().expect("no thread panics with the lock"));
        self.changed.notify_one();
    }
}

/// Runs the machine and shows its screen in `window` about 60 times a
/// second, while one thread paints and another sends the window's keys to
/// the console and its mouse to the pointer (ADR-0055). Closing the window
/// stops the machine, which shows as [`Stop::StepLimit`].
fn run_with_window(
    system: &mut System<HostInput, io::Stdout>,
    window: Window,
    events: Receiver<Event>,
    keys: Sender<io::Result<Vec<u8>>>,
) -> io::Result<Stop> {
    let shared = Arc::new(Shared::default());
    let pointer = system.pointer_sender();
    {
        let shared = Arc::clone(&shared);
        thread::spawn(move || pass_on(&events, &keys, &pointer, &shared));
    }
    {
        let shared = Arc::clone(&shared);
        thread::spawn(move || paint(window, &shared));
    }
    loop {
        if let Some(stop) = system.run_until(Instant::now() + FRAME)? {
            return Ok(stop);
        }
        let picture = system.picture();
        shared.change(|next| next.picture = Some(picture));
        if shared.closed.load(Ordering::Relaxed) {
            return Ok(Stop::StepLimit);
        }
    }
}

/// Passes the window's events on to the machine, until the window closes.
fn pass_on(
    events: &Receiver<Event>,
    keys: &Sender<io::Result<Vec<u8>>>,
    pointer: &Sender<PointerEvent>,
    shared: &Shared,
) {
    for event in events {
        let to_pointer = match event {
            Event::Keys(octets) => {
                let _ = keys.send(Ok(octets));
                continue;
            }
            Event::Move { x, y } => PointerEvent::Move { x, y },
            Event::Press { x, y, button } => PointerEvent::Press { x, y, button },
            Event::Release { x, y, button } => PointerEvent::Release { x, y, button },
            Event::Wheel { x, y, direction } => PointerEvent::Wheel { x, y, direction },
            Event::Expose => {
                shared.change(|next| next.exposed = true);
                continue;
            }
            Event::Close => break,
            Event::Error(_) => continue,
        };
        let _ = pointer.send(to_pointer);
    }
    shared.closed.store(true, Ordering::Relaxed);
}

/// Shows each picture as soon as there is one, or the latest if several
/// came meanwhile, until the window is gone. A picture like the one shown
/// costs only a comparison.
fn paint(mut window: Window, shared: &Shared) {
    let mut shown = None;
    loop {
        let (picture, exposed) = {
            let next = shared.next.lock().expect("no thread panics with the lock");
            let mut next = shared
                .changed
                .wait_while(next, |next| next.picture.is_none())
                .expect("no thread panics with the lock");
            (next.picture.take(), std::mem::take(&mut next.exposed))
        };
        if exposed {
            window.forget();
        } else if picture == shown {
            continue;
        }
        shown = picture;
        if let Some(picture) = &shown
            && window.show(&picture.to_rgb()).is_err()
        {
            shared.closed.store(true, Ordering::Relaxed);
            return;
        }
    }
}

/// `tos fsck`: checks the disk image `path`. The status is 1 if something is
/// wrong with it.
fn fsck(path: &str) -> ExitCode {
    let mut image = match fs::read(path) {
        Ok(image) => image,
        Err(e) => {
            eprintln!("tos: {path}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let blocks = tos::mkfs::recover(&mut image);
    if blocks > 0 {
        println!("{path}: the journal holds {blocks} blocks, for the next boot");
    }
    // Files that were open without a name are no error: the kernel frees them.
    let (orphans, wrong): (Vec<_>, Vec<_>) = tos::mkfs::check(&image)
        .into_iter()
        .partition(|w| w.ends_with(tos::mkfs::NO_NAME));
    if !orphans.is_empty() {
        let n = orphans.len();
        println!("{path}: {n} files without a name, which the next boot frees");
    }
    for w in &wrong {
        println!("{path}: {w}");
    }
    if wrong.is_empty() {
        println!("{path}: right");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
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
    if args.first().is_some_and(|a| a == "fsck") {
        let [_, image] = args.as_slice() else {
            eprintln!("tos: fsck takes one image\n\n{USAGE}");
            return ExitCode::from(USAGE_ERROR);
        };
        return fsck(image);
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
