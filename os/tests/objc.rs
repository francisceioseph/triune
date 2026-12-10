//! Runs programs that use `libtobjc`, the runtime of Triune Objective-C (ADR-0031), on
//! Triune OS: C written by hand in the form `tobjc` emits.

use std::io::Cursor;
use std::path::Path;

use tos::mkfs::Fs;
use tvm::device::Disk;
use tvm::machine::{Config, Stop};
use tvm::platform::System;

/// No program here needs more instructions than this.
const LIMIT: u64 = 100_000_000;

/// RAM for the tests: 3¹⁴ trytes, 2187 pages.
const RAM: usize = 4_782_969;

/// Boots Triune OS with the C program `os/tests/objc/NAME.c` as the shell
/// that `init` starts; returns how the machine stopped and what the program
/// wrote.
fn run(name: &str) -> (Stop, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/objc")
        .join(format!("{name}.c"));
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let init = tos::program("init").unwrap();
    let mut fs = Fs::new(1000, 100);
    fs.add_device("/dev/console", 1).unwrap();
    fs.add_file("/bin/init", &init.to_octets()).unwrap();
    fs.add_file("/bin/sh", &program.to_octets()).unwrap();
    let disk = Cursor::new(fs.image().unwrap());

    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let config = Config { ram_size: RAM };
    let mut system =
        System::boot(config, &firmware, Some(&kernel), &b""[..], Vec::new()).expect("boots");
    system.attach_disk(Disk::new(Box::new(disk)).expect("a disk"));
    let stop = system.run(Some(LIMIT)).expect("no host I/O error");
    let output = String::from_utf8_lossy(&system.into_output()).into_owned();
    // The kernel's two lines of boot messages give sizes that depend on
    // the build.
    let rest = output.splitn(3, '\n').nth(2).unwrap_or("").to_owned();
    (stop, rest)
}

#[test]
fn the_runtime_sends_messages() {
    let (stop, output) = run("runtime");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "nil: 0 0 1\n\
         count: 2\n\
         (Animal says ...)\n\
         Woof\n\
         ...\n\
         inherited: Rex has 4 legs\n\
         64-bit: 5000000000\n\
         stack: 7654321\n\
         responds: 1 0 1\n\
         description: Dog, 3 octets\n\
         after retain and release: 2\n\
         Rex leaves\n\
         Tom leaves\n\
         count: 0\n\
         Woof\n"
    );
}

#[test]
fn a_message_nobody_answers_aborts() {
    let (stop, output) = run("missing");
    assert_eq!(output, "before\nTOObject does not respond to fly\n");
    assert_eq!(stop, Stop::Exit(134), "128 + SIGABRT, passed on by init");
}

