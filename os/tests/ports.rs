//! Runs the programs of `os/ports/`, which were not written for Triune OS
//! (ADR-0072), and compares them with the same sources built on Linux.

mod typing;

use std::fmt::Write;
use std::io::Cursor;

use tos::mkfs::Fs;
use tvm::device::Disk;
use tvm::machine::{Config, Stop};
use tvm::platform::System;
use typing::{AtMarkers, SharedOutput};

/// No program here needs more instructions than this.
const LIMIT: u64 = 400_000_000;

/// RAM for the tests: 3¹⁵ trytes, as `tos run` has. The coroutines of Lua need more than
/// a third of it.
const RAM: usize = 14_348_907;

/// A disk with `programs` in `/bin`, and `files`, `(path, text)`.
fn disk(programs: &[&str], files: &[(&str, &str)]) -> Disk {
    let mut fs = Fs::new(2000, 100);
    fs.add_device("/dev/console", 1).unwrap();
    fs.mkdir("/tmp").unwrap();
    tos::add_libraries(&mut fs).unwrap();
    for name in ["init", "sh"].iter().chain(programs) {
        let exec = tos::program(name).unwrap_or_else(|e| panic!("{name}: {}", e.join("\n")));
        fs.add_file(&format!("/bin/{name}"), &exec.to_octets())
            .unwrap();
    }
    for (path, text) in files {
        fs.add_file(path, text.as_bytes()).unwrap();
    }
    Disk::new(Box::new(Cursor::new(fs.image().unwrap()))).expect("a disk")
}

/// Boots with `programs` in `/bin` and `files` on the disk, types `input`, and
/// returns how the machine stopped and what it wrote after the kernel's two
/// lines.
fn boot(programs: &[&str], files: &[(&str, &str)], input: &str) -> (Stop, String) {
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
    system.attach_disk(disk(programs, files));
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

/// Lua runs the programs of `ports/language.lua` and `ports/system.lua` as the same
/// sources do on Linux.
#[test]
fn lua_runs_as_on_linux() {
    let files = [
        ("/language.lua", include_str!("ports/language.lua")),
        ("/system.lua", include_str!("ports/system.lua")),
    ];
    let typed = "lua language.lua\nlua system.lua 2>&1\nlua\n0.1 + 0.2\n2^0.5\n\x04exit\n";
    let (stop, output) = boot(&["lua", "true", "cat", "echo"], &files, typed);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let want = format!(
        "/ $ lua language.lua\n{}/ $ lua system.lua 2>&1\n{}/ $ lua\n\
         Lua 5.4.9  Copyright (C) 1994-2026 Lua.org, PUC-Rio\n> 0.1 + 0.2\n0.3\n\
         > 2^0.5\n1.4142135623731\n> \n/ $ exit\n",
        include_str!("ports/language.out"),
        include_str!("ports/system.out"),
    );
    for (n, (found, want)) in output.lines().zip(want.lines()).enumerate() {
        assert_eq!(found, want, "line {n} of\n{output}");
    }
    assert_eq!(output.len(), want.len(), "{output}");
}

/// The C file that kilo edits, and what is typed at it.
const EDITED: &str = include_str!("ports/kilo.c");
const KEYS: &str = include_str!("ports/kilo.keys");

/// The keys that a part of `kilo.keys` stands for.
fn keys(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next().expect("an escape") {
            'e' => '\x1b',
            'r' => '\r',
            't' => '\t',
            '\\' => '\\',
            'x' => {
                let digits: String = chars.by_ref().take(2).collect();
                char::from(u8::from_str_radix(&digits, 16).expect("two digits"))
            }
            other => panic!("\\{other}"),
        });
    }
    out
}

/// What each screen of kilo changes in the one before, without the messages,
/// which go away with time. `frames` in `ports/expect.py` does the same.
fn frames(output: &str) -> String {
    let mut text = String::new();
    let mut before: Vec<&str> = Vec::new();
    for frame in output.split("\x1b[?25l").skip(1) {
        let mut rows: Vec<&str> = frame.split("\r\n").collect();
        let last = rows.pop().expect("a row");
        // The cursor is put in its place after the message.
        let show = last.find("\x1b[?25h").expect("the cursor shows again");
        let cursor = last[..show].rfind("\x1b[").expect("a position");
        rows.push(&last[cursor..show]);
        text.push_str("--\n");
        for (i, row) in rows.iter().enumerate() {
            if before.get(i) != Some(row) {
                let row = row.replace('\x1b', "^[");
                writeln!(text, "{}: {row}", i + 1).unwrap();
            }
        }
        before = rows;
    }
    text
}

/// Boots from `disk` on a terminal of 24 rows and 80 columns, and types
/// `parts`. `watch` sees the machine and what it has written every few
/// instructions.
fn boot_typing(
    disk: Disk,
    parts: &[(&str, &[u8])],
    mut watch: impl FnMut(&System<AtMarkers, SharedOutput>, &[u8]),
) -> (Stop, String) {
    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let output = SharedOutput::default();
    let (input, clock) = AtMarkers::new(parts, &output);
    let config = Config { ram_size: RAM };
    let mut system =
        System::boot(config, &firmware, Some(&kernel), input, output.clone()).expect("boots");
    system.attach_disk(disk);
    system.window_size().set(24, 80);
    let stop = loop {
        let stop = system
            .run(Some(system.steps() + 10_000))
            .expect("no host I/O error");
        clock.set(system.steps());
        if stop != Stop::StepLimit || system.steps() >= LIMIT {
            break stop;
        }
        watch(&system, &output.0.borrow());
    };
    let text = String::from_utf8_lossy(&output.0.borrow()).into_owned();
    (stop, text.splitn(3, '\n').nth(2).unwrap_or("").to_owned())
}

/// kilo opens a file, colors it, finds, changes and saves, and every screen
/// it draws is the one it draws on Linux. It leaves the terminal as it was:
/// `cat` then reads a line, which the kernel echoes.
#[test]
fn kilo_draws_and_saves_as_on_linux() {
    let typed: Vec<(String, String)> = KEYS
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let (marker, part) = line.split_once('\t').expect("a tab");
            (keys(marker), keys(part))
        })
        .collect();
    let mut parts: Vec<(&str, &[u8])> = vec![("$ ", b"kilo t.c\r")];
    parts.extend(typed.iter().map(|(m, k)| (m.as_str(), k.as_bytes())));
    parts.push(("$ ", b"cat t.c\r"));
    parts.push(("$ ", b"cat\r"));
    parts.push(("cat\n", b"cooked\n\x04"));
    parts.push(("$ ", b"exit\r"));
    let (stop, output) = boot_typing(
        disk(&["kilo", "cat"], &[("/t.c", EDITED)]),
        &parts,
        |_, _| (),
    );
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let (drawn, rest) = output.rsplit_once("\x1b[?25h").expect("a screen");
    let drawn = frames(&format!("{drawn}\x1b[?25h"));
    let expected = include_str!("ports/kilo.out");
    for (i, (ours, theirs)) in drawn.split("--\n").zip(expected.split("--\n")).enumerate() {
        assert_eq!(ours, theirs, "screen {i}");
    }
    assert_eq!(drawn, expected);
    let saved = include_str!("ports/kilo.saved");
    assert!(rest.contains(saved), "{rest}");
    assert!(rest.contains("cooked\ncooked\n"), "{rest}");
}

/// A window that changes its size while kilo waits for a key does not end
/// it: the kernel does not start the interrupted `read` again (ADR-0045),
/// and kilo does, the one change made to it.
#[test]
fn kilo_outlives_a_new_window_size() {
    // 30 rows give 28 of text and the state on row 29.
    let state = format!("\x1b[7m{:<96}1/40", "t.c - 40 lines ");
    let mut resized = false;
    let (stop, output) = boot_typing(
        disk(&["kilo"], &[("/t.c", EDITED)]),
        &[
            ("$ ", b"kilo t.c\r"),
            (&state, b"\x1b[B"),
            ("\x1b[2;1H\x1b[?25h", b"\x11"),
            ("$ ", b"exit\r"),
        ],
        |system, output| {
            if !resized && output.ends_with(b"\x1b[1;1H\x1b[?25h") {
                system.window_size().set(30, 100);
                resized = true;
            }
        },
    );
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let last = output.rsplit("\x1b[?25l").next().expect("a screen");
    assert_eq!(
        last.split("\x1b[7m")
            .next()
            .unwrap()
            .matches("\r\n")
            .count(),
        28
    );
}

/// The demo of milestone M21: a script with functions, `case` and `$(...)`
/// uses what a program in zForth computes; then kilo changes a line of the
/// script, and it runs again. Neither program was written for this
/// system.
#[test]
fn a_script_runs_zforth_and_kilo_changes_the_script() {
    let image = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = Disk::new(Box::new(Cursor::new(image))).expect("a disk");
    let right = "\x1b[C".repeat("limit=5".len());
    let (stop, output) = boot_typing(
        disk,
        &[
            ("$ ", b"cp /etc/demo.sh .\r"),
            ("$ ", b"./demo.sh\r"),
            ("$ ", b"kilo demo.sh\r"),
            ("find", b"\x06limit=\r"),
            ("\x1b[1;1H\x1b[?25h", right.as_bytes()),
            ("\x1b[1;8H\x1b[?25h", b"\x7f2\x13"),
            ("bytes written", b"\x11"),
            ("$ ", b"./demo.sh\r"),
            ("$ ", b"exit\r"),
        ],
        |_, _| (),
    );
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let squares = "1 squared is 1 and odd\n\
                   2 squared is 4 and even\n\
                   3 squared is 9 and odd\n\
                   4 squared is 16 and even\n\
                   5 squared is 25 and odd\n";
    let (first, rest) = output.split_once("kilo demo.sh").expect("kilo");
    assert!(first.contains(squares), "{first}");
    let again = rest.rsplit_once("\x1b[?25h").expect("a screen").1;
    let two = squares.split_inclusive('\n').take(2).collect::<String>();
    assert!(
        again.contains(&format!("./demo.sh\n{two}/home/me $")),
        "{again}"
    );
}

/// A key typed in kilo, as the difference between 20 keys and none, in the
/// file of the test above.
#[test]
#[ignore = "a tool: prints an instruction count"]
fn a_key_in_kilo() {
    let session = |keys: usize| {
        let typed = format!("\x1b[B{}\x1b[B", "x".repeat(keys));
        let mut steps = 0;
        let (stop, output) = boot_typing(
            disk(&["kilo"], &[("/t.c", EDITED)]),
            &[
                ("$ ", b"kilo t.c\r"),
                ("find", typed.as_bytes()),
                ("\x1b[3;", b"\x13"),
                ("bytes written", b"\x11"),
                ("$ ", b"exit\r"),
            ],
            |system, _| steps = system.steps(),
        );
        assert_eq!(stop, Stop::Exit(0), "{output}");
        steps
    };
    eprintln!("a key in kilo: {}", (session(20) - session(0)) / 20);
}
