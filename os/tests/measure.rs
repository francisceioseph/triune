//! Counts the instructions of a few shell sessions, to compare builds of
//! the compiler and the runtime (ADR-0050, ADR-0053).
//!
//! `cargo test --release -p tos --test measure -- --ignored --nocapture`
//! prints one line per case: the instructions the work took, beyond those
//! of booting and exiting.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use tvm::device::{Arrival, Disk, Input};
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
        (
            "calling a function in a for loop",
            "f() { :; }\nfor x in a b c d e f g h i j; do f $x; done\n".to_owned(),
            10,
        ),
        (
            "i=$((i + 1)) in a for loop",
            "for x in a b c d e f g h i j; do i=$((i + 1)); done\n".to_owned(),
            10,
        ),
        (
            "X=$(:) in a for loop",
            "for x in a b c d e f g h i j; do X=$(:); done\n".to_owned(),
            10,
        ),
        (
            "running an empty script",
            "echo : > /tmp/s\nsh /tmp/s\nsh /tmp/s\n".to_owned(),
            2,
        ),
        (
            "zforth, which loads its core",
            "zforth -q /lib/zforth/core.zf < /dev/console\n\x04".to_owned(),
            1,
        ),
    ];
    eprintln!("boot and exit: {base}");
    for (name, input, n) in cases {
        let s = steps(&disk, &input) - base;
        eprintln!("{name}: {}", s / n);
    }
    // A folder of programs read and shown by files, beyond an empty one.
    let files = |folder: &str| steps(&disk, &format!("files {folder}\n\x1bq"));
    eprintln!("files /bin, beyond /tmp: {}", files("/bin") - files("/tmp"));
    let deep = |keys: &str| steps(&disk, &format!("files /bin\n{keys}\x1bq"));
    eprintln!(
        "/bin in columns, beyond the table: {}",
        deep("\x1b1") - deep("")
    );
    // As root, to whom /bin belongs.
    let sort = |keys: &str| steps(&disk, &format!("su -c 'files /bin'\n{keys}\x1bq"));
    eprintln!("sorting /bin in files: {}", sort("\x1b4") - sort(""));
    eprintln!(
        "copying the largest program: {}",
        sort("\x1b4\x1b[F\x1bc\x1bv") - sort("\x1b4\x1b[F\x1bc")
    );
    // A key typed in edit, as the difference between 20 keys and none.
    let edit = |keys: usize| steps(&disk, &format!("edit /tmp/e\n{}\x13\x11", "x".repeat(keys)));
    eprintln!("a key in edit: {}", (edit(20) - edit(0)) / 20);
}

/// Prints what `sh` and `ls` are made of, as `tld --map` does.
#[test]
#[ignore = "a tool: prints the sizes of programs"]
fn sizes() {
    let libraries = tos::libraries().unwrap();
    let libraries = libraries
        .into_iter()
        .map(|l| (l.library.stub.name, l.library.file));
    let programs = tos::program_names().unwrap().into_iter().map(|name| {
        let exec = tos::program(&name).unwrap();
        (name, exec)
    });
    for (name, exec) in libraries.chain(programs) {
        eprintln!(
            "{name}: text {}, constants {}, data {}, bss {}, file {}",
            exec.text.len(),
            exec.rodata.len(),
            exec.data.len(),
            exec.bss_size,
            exec.to_octets().len()
        );
    }
    for name in ["sh", "ls"] {
        let map = tld::size_map(&tos::program_inputs(name).unwrap());
        let lines: Vec<&str> = map.lines().take(120).collect();
        eprintln!("\n{name}\n{}", lines.join("\n"));
    }
}

/// Samples `pc` every 97 instructions of a session, and prints where the
/// samples fall: kernel functions, and user functions by program. The variable
/// `TOS_PROFILE` gives another session, without its `exit`.
#[test]
#[ignore = "a tool: prints a profile"]
fn profile() {
    let disk = tos::system_disk().unwrap();
    let (kernel, kernel_symbols) = tos::kernel_with_symbols().unwrap();
    let programs: Vec<_> = ["sh", "ls", "wc", "sort", "echo", "awk"]
        .into_iter()
        .map(|n| {
            (
                n,
                tos::program(n).unwrap(),
                tos::program_symbols(n).unwrap(),
            )
        })
        .collect();
    let libraries = tos::libraries().unwrap();
    let typed = std::env::var("TOS_PROFILE").unwrap_or_else(|_| {
        "ls -l /bin > /tmp/l\nsort /tmp/l > /tmp/s\nls /bin | wc -l\n\n\n".to_owned()
    });
    let input = format!("{typed}\nexit\n");
    let mut system = System::boot(
        Config { ram_size: RAM },
        &tos::firmware().unwrap(),
        Some(&kernel),
        Cursor::new(input.into_bytes()),
        Vec::new(),
    )
    .unwrap();
    system.attach_disk(Disk::new(Box::new(Cursor::new(disk))).unwrap());
    let mut counts: HashMap<String, u64> = HashMap::new();
    let mut total = 0;
    // Every program starts at the same address, so the instruction at `pc`
    // tells which one runs; a program is kept while it agrees.
    let mut current = 0;
    'run: loop {
        for _ in 0..97 {
            if system.step().unwrap().is_some() {
                break 'run;
            }
        }
        let hart = system.hart();
        let pc = i128::from(hart.pc());
        let name = if pc < tos::USER_BASE {
            tos::symbol_at(&kernel_symbols, pc)
                .unwrap_or("?")
                .to_owned()
        } else if let Some(l) = libraries
            .iter()
            .rev()
            .find(|l| i128::from(l.library.file.text_base) <= pc)
        {
            let symbol = tos::symbol_at(&l.symbols, pc).unwrap_or("?");
            format!("{}: {symbol}", l.library.stub.name)
        } else {
            let word = hart.fetch(system.board()).ok().map(|(w, _)| w);
            let agrees = |i: usize| {
                let at = usize::try_from(pc - tos::USER_BASE).unwrap();
                let text = &programs[i].1.text;
                word.is_some()
                    && at + 2 < text.len()
                    && word
                        == Some(tisa::Word::from_trytes([
                            text[at],
                            text[at + 1],
                            text[at + 2],
                        ]))
            };
            if !agrees(current)
                && let Some(i) = (0..programs.len()).find(|i| agrees(*i))
            {
                current = i;
            }
            if agrees(current) {
                let (n, _, symbols) = &programs[current];
                format!("{n}: {}", tos::symbol_at(symbols, pc).unwrap_or("?"))
            } else {
                "(another program)".to_owned()
            }
        };
        *counts.entry(name).or_default() += 1;
        total += 1;
    }
    let mut v: Vec<_> = counts.into_iter().collect();
    v.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
    eprintln!("{} instructions", system.steps());
    for (name, c) in v.iter().take(60) {
        let tenths = c * 1000 / total;
        eprintln!("{:3}.{}% {name}", tenths / 10, tenths % 10);
    }
}

/// What somebody typed, who types nothing more but is still there.
struct Waiting(Cursor<Vec<u8>>);

impl Input for Waiting {
    fn next(&mut self, _wait: bool) -> std::io::Result<Arrival> {
        let mut octet = [0];
        Ok(match self.0.read(&mut octet)? {
            0 => Arrival::NotYet,
            _ => Arrival::Octet(octet[0]),
        })
    }
}

/// The same for the desktop (ADR-0099), while the mouse drags the window of Files:
/// what each process does for a move.
#[test]
#[ignore = "a tool: prints a profile"]
fn desktop() {
    use tvm::screen::PointerEvent;
    const MOVES: i64 = 20;
    let disk = tos::system_disk().unwrap();
    let (kernel, kernel_symbols) = tos::kernel_with_symbols().unwrap();
    let programs = ["windows", "workspace"].map(|n| {
        (
            n,
            tos::program(n).unwrap(),
            tos::program_symbols(n).unwrap(),
        )
    });
    let libraries = tos::libraries().unwrap();
    let mut system = System::boot(
        Config { ram_size: RAM },
        &tos::firmware().unwrap(),
        Some(&kernel),
        Waiting(Cursor::new(b"workspace\n".to_vec())),
        Vec::new(),
    )
    .unwrap();
    system.attach_disk(Disk::new(Box::new(Cursor::new(disk))).unwrap());
    system.run(Some(100_000_000)).unwrap();
    let mut counts: HashMap<String, u64> = HashMap::new();
    let mut total = 0;
    let mut current = "";
    system.push_pointer(PointerEvent::Press {
        x: 400,
        y: 50,
        button: 1,
    });
    for i in 0..MOVES {
        system.push_pointer(PointerEvent::Move {
            x: 400 + 4 * i,
            y: 50 + 10 * i,
        });
        let end = system.steps() + 3_000_000;
        while system.steps() < end {
            for _ in 0..97 {
                assert!(system.step().unwrap().is_none(), "the machine stopped");
            }
            let hart = system.hart();
            let pc = i128::from(hart.pc());
            let name = if pc < tos::USER_BASE {
                let symbol = tos::symbol_at(&kernel_symbols, pc).unwrap_or("?");
                format!("kernel: {symbol}")
            } else if let Some(l) = libraries
                .iter()
                .rev()
                .find(|l| i128::from(l.library.file.text_base) <= pc)
            {
                let symbol = tos::symbol_at(&l.symbols, pc).unwrap_or("?");
                format!("{current}: {}: {symbol}", l.library.stub.name)
            } else {
                let word = hart.fetch(system.board()).ok().map(|(w, _)| w);
                let at = usize::try_from(pc - tos::USER_BASE).unwrap();
                let found = programs.iter().find(|(_, exec, _)| {
                    at + 2 < exec.text.len()
                        && word
                            == Some(tisa::Word::from_trytes([
                                exec.text[at],
                                exec.text[at + 1],
                                exec.text[at + 2],
                            ]))
                });
                match found {
                    Some((n, _, symbols)) => {
                        current = n;
                        format!("{n}: {}", tos::symbol_at(symbols, pc).unwrap_or("?"))
                    }
                    None => "(another program)".to_owned(),
                }
            };
            *counts.entry(name).or_default() += 1;
            total += 1;
        }
    }
    counts.retain(|n, _| !n.contains("scheduler") && !n.contains("idle"));
    let mut v: Vec<_> = counts.into_iter().collect();
    v.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
    let work: u64 = v.iter().map(|(_, c)| *c).sum();
    eprintln!(
        "{} instructions for a move, of {}",
        work * 97 / MOVES.unsigned_abs(),
        total * 97 / MOVES.unsigned_abs()
    );
    for (name, c) in v.iter().take(60) {
        eprintln!("{:8} {name}", c * 97 / MOVES.unsigned_abs());
    }
}

/// What `awk` costs in different kinds of work (ADR-0097).
#[test]
#[ignore = "a tool: prints instruction counts"]
fn awk() {
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let made =
        "awk 'BEGIN { for (i = 0; i < 300; i++) print i, \"word\" i % 17, i * 3 }' > /tmp/n\n";
    let base = steps(&disk, made);
    let cases = [
        ("starting", "BEGIN { }", 1),
        ("s += i", "BEGIN { while (i < 3000) { s += i; i++ } }", 3000),
        (
            "s = s \"ab\"",
            "BEGIN { for (i = 0; i < 1000; i++) s = s \"ab\" }",
            1000,
        ),
        (
            "a[i] = i",
            "BEGIN { for (i = 0; i < 1000; i++) a[i] = i }",
            1000,
        ),
        (
            "f(n)",
            "function f(n) { return n < 2 ? n : f(n - 1) + f(n - 2) } BEGIN { f(14) }",
            1219,
        ),
        ("print a line", "{ print }", 300),
        ("sum a field", "{ s += $3 } END { print s }", 300),
        (
            "count words",
            "{ c[$2]++ } END { for (w in c) print w, c[w] }",
            300,
        ),
        ("match a line", "/9$/ { n++ } END { print n }", 300),
        ("gsub", "{ gsub(/[0-9]/, \"#\"); print }", 300),
        ("printf", "{ printf \"%5d %s\\n\", $1, $2 }", 300),
    ];
    for (name, program, n) in cases {
        let work = format!("{made}awk '{program}' /tmp/n > /tmp/o\n");
        let took = steps(&disk, &work) - base;
        println!("{name:<14} {took:>11} instructions, {:>7} each", took / n);
    }
}
