//! Runs the programs of `os/ports/`, which were not written for Triune OS
//! (ADR-0072), and compares them with the same sources built on Linux.

use std::io::Cursor;

use tos::mkfs::Fs;
use tvm::device::Disk;
use tvm::machine::{Config, Stop};
use tvm::platform::System;

/// No program here needs more instructions than this.
const LIMIT: u64 = 400_000_000;

/// RAM for the tests: 3¹⁴ trytes, 2187 pages.
const RAM: usize = 4_782_969;

/// Boots with `programs` in `/bin` and `files` on the disk, types `input`, and
/// returns how the machine stopped and what it wrote after the kernel's two
/// lines.
fn boot(programs: &[&str], files: &[(&str, &str)], input: &str) -> (Stop, String) {
    let mut fs = Fs::new(1000, 100);
    fs.add_device("/dev/console", 1).unwrap();
    fs.mkdir("/tmp").unwrap();
    for name in ["init", "sh"].iter().chain(programs) {
        let exec = tos::program(name).unwrap_or_else(|e| panic!("{name}: {}", e.join("\n")));
        fs.add_file(&format!("/bin/{name}"), &exec.to_octets())
            .unwrap();
    }
    for (path, text) in files {
        fs.add_file(path, text.as_bytes()).unwrap();
    }
    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let config = Config { ram_size: RAM };
    let mut system = System::boot(
        config,
        &firmware,
        Some(&kernel),
        input.as_bytes(),
        Vec::new(),
    )
    .expect("boots");
    let disk = Cursor::new(fs.image().unwrap());
    system.attach_disk(Disk::new(Box::new(disk)).expect("a disk"));
    let stop = system.run(Some(LIMIT)).expect("no host I/O error");
    let output = String::from_utf8_lossy(&system.into_output()).into_owned();
    (stop, output.splitn(3, '\n').nth(2).unwrap_or("").to_owned())
}

/// The words of zForth, with its `core.zf`.
const CORE: (&str, &str) = (
    "/lib/zforth/core.zf",
    include_str!("../ports/zforth/root/lib/zforth/core.zf"),
);

/// zForth loads its core, defines words, and goes on after an error, which
/// leaves by `longjmp`, with the words it had.
#[test]
fn zforth_runs_as_on_linux() {
    let program = include_str!("ports/zforth.zf");
    let run = "zforth -q /lib/zforth/core.zf < /t.zf";
    let (stop, output) = boot(
        &["zforth"],
        &[CORE, ("/t.zf", program)],
        &format!("{run}\nexit\n"),
    );
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let text = output
        .strip_prefix(&format!("/ $ {run}\n0x"))
        .and_then(|t| t.strip_suffix("/ $ exit\n"))
        .unwrap_or_else(|| panic!("{output}"));
    // The address it writes first is its own.
    let text = text.split_once('\n').expect("an address").1;
    assert_eq!(text, include_str!("ports/zforth.out"));
}
