//! Runs the programs of `conformance/platform` on TVM's full platform
//! (spec §9.6 to §9.10), and the example kernels of `firmware/examples`,
//! the M3 demo among them.
//!
//! A program states its expected exit status with `; expect: exit N` and
//! its console output with `; output: TEXT`, where `\n` stands for a new
//! line. `; disk: N` attaches a disk of N blocks whose trytes are all 0, and
//! `; harts: N` gives the machine N harts instead of one. A
//! program whose name is `devices.s` runs as firmware with no kernel; every
//! other one runs as a kernel on `firmware/firmware.s`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tisa::image::Image;
use tvm::device::{BLOCK_OCTETS, Disk};
use tvm::machine::{Config, Stop};
use tvm::platform::{KERNEL_BASE, MIN_RAM_SIZE, System};

/// No program needs more instructions than this.
const LIMIT: u64 = 100_000;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn assemble(path: &Path, origin: i128) -> Image {
    let source = fs::read_to_string(path).expect("readable");
    let read = |p: &Path| fs::read_to_string(p);
    tas::assemble_at(&source, path.parent().expect("a directory"), &read, origin)
        .unwrap_or_else(|errors| panic!("{}: {errors:?}", path.display()))
        .image()
}

fn firmware() -> Image {
    assemble(&root().join("firmware/firmware.s"), tld::ORIGIN)
}

/// The value of the comment line `; key: value`.
fn header<'a>(source: &'a str, key: &str) -> Option<&'a str> {
    source
        .lines()
        .find_map(|l| l.trim().strip_prefix(&format!("; {key}:")))
        .map(str::trim)
}

/// Runs firmware and an optional kernel with `input` on the console, and
/// returns how the machine stopped and what it wrote.
fn run(firmware: &Image, kernel: Option<&Image>, input: &[u8]) -> (Stop, String) {
    run_with(MIN_RAM_SIZE, firmware, kernel, input)
}

/// As [`run`], with a disk of `blocks` blocks whose trytes are all 0, and whose
/// transfers take `latency` ticks.
fn run_with_disk(
    (blocks, latency): (u64, u32),
    firmware: &Image,
    kernel: Option<&Image>,
    input: &[u8],
) -> (Stop, String) {
    let config = Config {
        ram_size: MIN_RAM_SIZE,
    };
    let mut system = System::boot(config, firmware, kernel, input, Vec::new()).expect("boots");
    let image = io::Cursor::new(vec![0_u8; (blocks * BLOCK_OCTETS) as usize]);
    let mut disk = Disk::new(Box::new(image)).expect("a whole number of blocks");
    disk.set_latency(latency);
    system.attach_disk(disk);
    let stop = system.run(Some(LIMIT)).expect("no host I/O error");
    let output = String::from_utf8(system.into_output()).expect("ASCII output");
    (stop, output)
}

/// As [`run`], with `ram_size` trytes of RAM.
fn run_with(
    ram_size: usize,
    firmware: &Image,
    kernel: Option<&Image>,
    input: &[u8],
) -> (Stop, String) {
    let config = Config { ram_size };
    let mut system = System::boot(config, firmware, kernel, input, Vec::new()).expect("boots");
    let stop = system.run(Some(LIMIT)).expect("no host I/O error");
    let output = String::from_utf8(system.into_output()).expect("ASCII output");
    (stop, output)
}

/// Runs one program of `conformance/platform` and checks its expectations.
fn check(name: &str, input: &[u8]) {
    check_with(name, input, 0);
}

/// As [`check`], with a disk whose transfers take `latency` ticks.
fn check_with(name: &str, input: &[u8], latency: u32) {
    let path = root().join("conformance/platform").join(name);
    let source = fs::read_to_string(&path).expect("readable");
    let status: u8 = header(&source, "expect")
        .and_then(|e| e.strip_prefix("exit "))
        .and_then(|s| s.trim().parse().ok())
        .expect("an `; expect: exit N` line");
    let output = header(&source, "output").unwrap_or("").replace("\\n", "\n");
    let blocks: Option<u64> = header(&source, "disk").map(|n| n.parse().expect("a number"));
    let (stop, got) = if name == "devices.s" {
        run(&assemble(&path, tld::ORIGIN), None, input)
    } else {
        let kernel = assemble(&path, KERNEL_BASE.into());
        match blocks {
            Some(blocks) => run_with_disk((blocks, latency), &firmware(), Some(&kernel), input),
            None => run(&firmware(), Some(&kernel), input),
        }
    };
    assert_eq!(stop, Stop::Exit(status), "{name}");
    assert_eq!(got, output, "{name}");
}

/// Several harts run at once, and each run is as the one before.
#[test]
fn harts_take_turns() {
    let path = root().join("conformance/platform/harts.s");
    let source = fs::read_to_string(&path).expect("readable");
    let kernel = assemble(&path, KERNEL_BASE.into());
    let output = header(&source, "output").unwrap().replace("\\n", "\n");
    let harts = header(&source, "harts").unwrap().parse().unwrap();
    let run = || {
        let config = Config {
            ram_size: MIN_RAM_SIZE,
        };
        let input: &[u8] = b"";
        let mut system =
            System::boot(config, &firmware(), Some(&kernel), input, Vec::new()).expect("boots");
        system.set_harts(harts);
        let stop = system.run(Some(LIMIT)).expect("no host I/O error");
        let steps = system.steps();
        let output = String::from_utf8(system.into_output()).expect("ASCII output");
        (stop, output, steps)
    };
    let first = run();
    assert_eq!(
        (first.0, first.1.as_str()),
        (Stop::Exit(0), output.as_str())
    );
    assert_eq!(first, run());
}

#[test]
fn the_devices_behave_as_specified() {
    check("devices.s", b"AB");
}

#[test]
fn the_firmware_offers_its_services() {
    check("sbi.s", b"x");
}

#[test]
fn the_interrupt_controller_raises_s_external() {
    check("interrupts.s", b"ab");
}

#[test]
fn the_disk_moves_blocks() {
    // Any time that a transfer takes is right (spec §9.8).
    for latency in [0, 1, 50, 3000] {
        check_with("disk.s", b"", latency);
    }
}

#[test]
fn a_fetch_sees_code_that_changed() {
    for latency in [0, 50] {
        check_with("code.s", b"", latency);
    }
}

/// Every program in `conformance/platform` is run by a test above.
#[test]
fn every_platform_program_is_run() {
    let mut names: Vec<String> = fs::read_dir(root().join("conformance/platform"))
        .expect("the directory")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|n| Path::new(n).extension().is_some_and(|x| x == "s"))
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "code.s",
            "devices.s",
            "disk.s",
            "harts.s",
            "interrupts.s",
            "sbi.s"
        ]
    );
}

/// A failing check stops the machine with its number, so the tests cannot
/// pass by accident.
#[test]
fn a_failing_check_reports_its_number() {
    let path = root().join("conformance/platform/sbi.s");
    let source = fs::read_to_string(&path).expect("readable");
    let broken = source.replacen("LI      a1, 39366", "LI      a1, 39367", 1);
    assert_ne!(broken, source);
    let read = |p: &Path| fs::read_to_string(p);
    let kernel = tas::assemble_at(&broken, Path::new(""), &read, KERNEL_BASE.into())
        .expect("assembles")
        .image();
    let (stop, _) = run(&firmware(), Some(&kernel), b"");
    assert_eq!(stop, Stop::Exit(2));
}

#[test]
fn the_example_kernel_ticks_three_times() {
    let kernel = assemble(
        &root().join("firmware/examples/ticks.s"),
        KERNEL_BASE.into(),
    );
    let (stop, output) = run(&firmware(), Some(&kernel), b"");
    assert_eq!(stop, Stop::Exit(0));
    assert_eq!(
        output,
        "Hello from mode S.\ntick\ntick\ntick\nThree ticks: bye.\n"
    );
}

/// The example kernel sleeps until the console interrupts. Input given as
/// a byte string has all arrived, so one interrupt copies it all.
#[test]
fn the_echo_kernel_copies_input_on_interrupts() {
    let kernel = assemble(&root().join("firmware/examples/echo.s"), KERNEL_BASE.into());
    let (stop, output) = run(&firmware(), Some(&kernel), b"hello, world\nTernary 3!\n");
    assert_eq!(stop, Stop::Exit(0));
    assert_eq!(
        output,
        "HELLO, WORLD\nTERNARY 3!\nbye after 1 interrupt(s)\n"
    );
}

/// The M3 demo: preemption between A and B, which share one program at
/// the same virtual address, and C stopped by a page fault.
#[test]
fn the_monitor_runs_three_isolated_processes() {
    let kernel = assemble(
        &root().join("firmware/examples/monitor.s"),
        KERNEL_BASE.into(),
    );
    // The monitor uses physical pages up to 35, which end at 78 732.
    let (stop, output) = run_with(3 * 19_683, &firmware(), Some(&kernel), b"");
    assert_eq!(stop, Stop::Exit(0));
    assert_eq!(
        output,
        "[monitor] starting A, B and C, each in its own address space\n\
         A1\nB1\n\
         C: asking the monitor to write out its own memory\n\
         A2\nB2\n\
         C: refused with EFAULT; reading it directly instead\n\
         [monitor] C stopped: scause 15, stval 39366\n\
         B3\nA3\n\
         [monitor] B exited with status 0\n\
         [monitor] A exited with status 0\n\
         [monitor] every process has finished\n"
    );
}

#[test]
fn the_firmware_stops_without_a_kernel() {
    let (stop, output) = run(&firmware(), None, b"");
    assert_eq!(stop, Stop::Exit(70));
    assert_eq!(output, "firmware: no kernel\n");
}

/// The machine stops at the store to `EXIT` (spec §9.8), and does not go on when it
/// is run again.
#[test]
fn several_harts_stop_for_good() {
    let source = "        .global _start\n_start:\n        LI      t0, -6561\n        \
                  LI      t1, 7\n        SW      t1, 0(t0)\n        LI      t0, -2187\n        \
                  LI      t1, 33\n        SW      t1, 0(t0)\nhalt:   J       halt\n";
    let read = |p: &Path| fs::read_to_string(p);
    let kernel = tas::assemble_at(source, Path::new("."), &read, KERNEL_BASE.into())
        .expect("assembles")
        .image();
    let config = Config {
        ram_size: MIN_RAM_SIZE,
    };
    let input: &[u8] = b"";
    let mut system =
        System::boot(config, &firmware(), Some(&kernel), input, Vec::new()).expect("boots");
    system.set_harts(2);
    for _ in 0..3 {
        let stop = system.run(Some(LIMIT)).expect("no host I/O error");
        assert_eq!(stop, Stop::Exit(7));
    }
    assert_eq!(system.into_output(), b"");
}
