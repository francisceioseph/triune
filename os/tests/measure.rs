//! Counts the instructions of a few shell sessions, to compare builds of
//! the compiler and the runtime (ADR-0050, ADR-0053).
//!
//! `cargo test --release -p tos --test measure -- --ignored --nocapture`
//! prints one line per case: the instructions the work took, beyond those
//! of booting and exiting.

use std::io::Cursor;

use tvm::device::Disk;
use tvm::machine::{Config, Stop};
use tvm::platform::System;

/// RAM for the sessions: 3¹⁴ trytes, as the boot tests use.
const RAM: usize = 4_782_969;

/// The instructions of a session that types `input` and then `exit`.
fn steps(disk: &[u8], input: &str) -> u64 {
    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap();
    let input = format!("{input}exit\n").into_bytes();
    let mut system = System::boot(
        Config { ram_size: RAM },
        &firmware,
        Some(&kernel),
        Cursor::new(input),
        Vec::new(),
    )
    .unwrap();
    system.set_epoch(tisa::Word::new(1_765_324_800).unwrap());
    system.attach_disk(Disk::new(Box::new(Cursor::new(disk.to_vec()))).unwrap());
    match system.run(Some(400_000_000)).unwrap() {
        Stop::Exit(_) => system.steps(),
        other => panic!("the session stopped with {other:?}"),
    }
}

#[test]
#[ignore = "a tool: prints instruction counts"]
fn instructions() {
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let base = steps(&disk, "");
    let cases = [
        ("an empty line", "\n".repeat(10), 10),
        ("ls /bin | wc -l", "ls /bin | wc -l\n".to_owned(), 1),
        ("ls -l /bin", "ls -l /bin\n".to_owned(), 1),
        (
            "sort a file",
            "ls -l /bin > /tmp/l\nsort /tmp/l > /tmp/s\n".to_owned(),
            1,
        ),
        (
            "echo $X in a for loop",
            "for x in a b c d e f g h i j; do echo $x; done\n".to_owned(),
            1,
        ),
    ];
    eprintln!("boot and exit: {base}");
    for (name, input, n) in cases {
        let s = steps(&disk, &input) - base;
        eprintln!("{name}: {}", s / n);
    }
}
