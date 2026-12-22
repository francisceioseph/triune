//! The speed of TVM, in instructions a second, on five fixed workloads:
//! booting Triune OS, a shell session that lists `/bin`, a program that
//! draws all the time, a loop of arithmetic and a loop of loads and stores.
//!
//! `cargo bench -p tos --bench speed` runs them all;
//! `cargo bench -p tos --bench speed -- ls --runs 3` runs one, three times.
//!
//! `TIME` counts instructions, so each workload repeats exactly. The last
//! column is a hash of everything the run left behind: the console's
//! output, the registers, `pc`, the counters, `TIME` and all of RAM. It
//! must stay the same whatever an optimization changes in TVM, and so must
//! the number of instructions. Times come from the host: compare them only
//! on one idle computer.
//!
//! The machine runs on a thread named `tvm`, so that a profile can leave out
//! the building of Triune OS: `perf record` the benchmark, then
//! `perf report --comm tvm`.

use std::io::Cursor;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use tisa::image::Image;
use tisa::privileged::Csr;
use tisa::{Reg, Word};
use tos::mkfs::{Fs, FsError};
use tvm::bus::Bus;
use tvm::device::Disk;
use tvm::machine::{Config, Stop};
use tvm::platform::{System, TIMER_BASE};

/// RAM for every workload: 3¹⁴ trytes, as the boot tests use.
const RAM: usize = 4_782_969;

/// How many times each workload runs, unless `--runs` says otherwise.
const RUNS: usize = 5;

/// What a workload starts from.
struct Workload {
    name: &'static str,
    firmware: Image,
    kernel: Option<Image>,
    disk: Option<Vec<u8>>,
    input: &'static str,
}

/// What one run gave.
struct Run {
    steps: u64,
    time: Duration,
    hash: u64,
}

/// FNV-1a over 64-bit values.
fn mix(hash: u64, value: u64) -> u64 {
    (hash ^ value).wrapping_mul(0x0100_0000_01b3)
}

/// A hash of the state `system` stopped in.
fn hash(system: &System<Cursor<Vec<u8>>, Vec<u8>>) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325;
    let hart = system.hart();
    let word = |w: Word| w.value() as u64;
    for r in Reg::all() {
        h = mix(h, word(hart.regs.get(r)));
    }
    h = mix(h, word(hart.pc()));
    h = mix(h, word(hart.csrs.read(Csr::Cycle)));
    h = mix(h, word(hart.csrs.read(Csr::Instret)));
    let time = system.board().read_word(TIMER_BASE);
    h = mix(h, word(time.expect("TIME is a register")));
    for &octet in system.board().console.output().iter() {
        h = mix(h, octet.into());
    }
    for t in system.board().ram.as_slice() {
        h = mix(h, i64::from(*t) as u64);
    }
    h
}

/// Runs `workload` once. Only the machine's run is timed, not its setup.
fn run(workload: &Workload) -> Run {
    let mut system = System::boot(
        Config { ram_size: RAM },
        &workload.firmware,
        workload.kernel.as_ref(),
        Cursor::new(workload.input.as_bytes().to_vec()),
        Vec::new(),
    )
    .expect("the workload fits the machine");
    system.set_epoch(Word::new(1_765_324_800).expect("a word"));
    if let Some(disk) = &workload.disk {
        system.attach_disk(Disk::new(Box::new(Cursor::new(disk.clone()))).expect("a disk image"));
    }
    let start = Instant::now();
    let stop = system.run(None).expect("no host I/O error");
    let time = start.elapsed();
    assert!(
        matches!(stop, Stop::Exit(0)),
        "{} stopped with {stop:?}",
        workload.name
    );
    Run {
        steps: system.steps(),
        time,
        hash: hash(&system),
    }
}

/// [`run`], on a thread named `tvm`.
fn on_thread(workload: &Workload) -> Run {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("tvm".to_owned())
            .spawn_scoped(scope, || run(workload))
            .expect("the host can start a thread")
            .join()
            .expect("the workload runs to its end")
    })
}

/// A disk whose `init` starts the program `speed/draw.to` as its shell.
fn draw_disk(dir: &Path) -> Result<Vec<u8>, Vec<String>> {
    let (init, draw) = (
        tos::program("init")?,
        tos::objc_program(&dir.join("draw.to"))?,
    );
    let err = |e: FsError| vec![e.to_string()];
    let mut fs = Fs::new(1000, 100);
    fs.add_device("/dev/console", 1).map_err(err)?;
    fs.add_device("/dev/screen", 2).map_err(err)?;
    fs.add_file("/bin/init", &init.to_octets()).map_err(err)?;
    fs.add_file("/bin/sh", &draw.to_octets()).map_err(err)?;
    tos::add_libraries(&mut fs)?;
    fs.image().map_err(err)
}

/// The workloads whose names are in `names`, or all of them.
fn workloads(names: &[String]) -> Result<Vec<Workload>, Vec<String>> {
    let wanted = |name: &str| names.is_empty() || names.iter().any(|n| n == name);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("benches/speed");
    let mut out = Vec::new();
    if wanted("boot") || wanted("ls") {
        let (firmware, kernel) = (tos::firmware()?, tos::kernel()?);
        let disk = tos::system_disk()?;
        for (name, input) in [("boot", "exit\n"), ("ls", "ls -l /bin\nexit\n")] {
            if wanted(name) {
                out.push(Workload {
                    name,
                    firmware: firmware.clone(),
                    kernel: Some(kernel.clone()),
                    disk: Some(disk.clone()),
                    input,
                });
            }
        }
    }
    if wanted("draw") {
        out.push(Workload {
            name: "draw",
            firmware: tos::firmware()?,
            kernel: Some(tos::kernel()?),
            disk: Some(draw_disk(&dir)?),
            input: "",
        });
    }
    for (name, source) in [
        ("arithmetic", include_str!("speed/arithmetic.s")),
        ("memory", include_str!("speed/memory.s")),
    ] {
        if wanted(name) {
            let read = |p: &Path| std::fs::read_to_string(p);
            let assembly = tas::assemble_at(source, &dir, &read, tld::ORIGIN)
                .map_err(|es| es.iter().map(ToString::to_string).collect::<Vec<_>>())?;
            out.push(Workload {
                name,
                firmware: assembly.image(),
                kernel: None,
                disk: None,
                input: "",
            });
        }
    }
    Ok(out)
}

fn main() -> ExitCode {
    let mut names = Vec::new();
    let mut runs = RUNS;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bench" => {} // what `cargo bench` passes
            "--runs" => {
                runs = args.next().and_then(|n| n.parse().ok()).unwrap_or(RUNS);
            }
            _ => names.push(arg),
        }
    }
    let workloads = match workloads(&names) {
        Ok(workloads) => workloads,
        Err(errors) => {
            eprintln!("{}", errors.join("\n"));
            return ExitCode::FAILURE;
        }
    };
    println!(
        "{:<11} {:>12} {:>9} {:>9} {:>9}  state",
        "workload", "instructions", "median s", "best s", "median M/s"
    );
    for workload in &workloads {
        let mut results: Vec<Run> = (0..runs.max(1)).map(|_| on_thread(workload)).collect();
        results.sort_by_key(|r| r.time);
        let (best, median) = (&results[0], &results[results.len() / 2]);
        assert!(
            results
                .iter()
                .all(|r| (r.steps, r.hash) == (best.steps, best.hash)),
            "{} does not repeat",
            workload.name
        );
        let seconds = median.time.as_secs_f64();
        #[allow(clippy::cast_precision_loss)] // far fewer than 2⁵³ instructions
        let speed = median.steps as f64 / seconds / 1e6;
        println!(
            "{:<11} {:>12} {seconds:>9.3} {:>9.3} {speed:>10.2}  {:016x}",
            workload.name,
            best.steps,
            best.time.as_secs_f64(),
            best.hash
        );
    }
    ExitCode::SUCCESS
}
