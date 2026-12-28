//! The assembler and the linker of Triune OS (ADR-0123): what they write must be what the
//! Rust ones write, octet by octet.

use std::fmt::Write as _;
use std::io::Cursor;
use std::path::Path;

use tos::mkfs::Fs;
use tvm::device::Disk;
use tvm::machine::{Config, Stop};
use tvm::platform::System;

/// No program here needs more instructions than this.
const LIMIT: u64 = 3_000_000_000;

/// RAM for the tests: 3¹⁴ trytes, 2187 pages.
const RAM: usize = 4_782_969;

/// Runs the lines of `script` with `files` in `/t`, which is where it starts, and returns
/// what it wrote.
fn run(files: &[(String, Vec<u8>)], script: &str) -> String {
    let mut fs = Fs::new(3000, 300);
    fs.add_device("/dev/console", 1).unwrap();
    fs.mkdir("/tmp").unwrap();
    tos::add_libraries(&mut fs).unwrap();
    tos::add_link_files(&mut fs).unwrap();
    for name in [
        "init", "sh", "tas", "tld", "cmp", "cat", "echo", "ls", "true",
    ] {
        let exec = tos::program(name).unwrap_or_else(|e| panic!("{name}: {}", e.join("\n")));
        fs.add_file(&format!("/bin/{name}"), &exec.to_octets())
            .unwrap();
    }
    for (path, octets) in files {
        fs.add_file(&format!("/t/{path}"), octets).unwrap();
    }
    fs.add_file("/t/script", script.as_bytes()).unwrap();
    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut system = System::boot(
        Config { ram_size: RAM },
        &firmware,
        Some(&kernel),
        &b"cd /t; sh script; exit\n"[..],
        Vec::new(),
    )
    .expect("boots");
    system.attach_disk(Disk::new(Box::new(Cursor::new(fs.image().unwrap()))).expect("a disk"));
    let stop = system.run(Some(LIMIT)).expect("no host I/O error");
    let steps = system.steps();
    let output = String::from_utf8_lossy(&system.into_output()).replace('\r', "");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    println!("{steps} steps");
    let start = output.find("; exit\n").expect("the line typed") + 7;
    output[start..].to_owned()
}

/// Assembles each of `sources`, a name and a text, here and there.
fn compare(sources: &[(&str, String)], debug: bool) {
    let mut files = Vec::new();
    let mut script = String::new();
    let mut wanted = String::new();
    for (name, text) in sources {
        let made = if debug {
            tas::assemble_object_debug(text, name, Path::new(""))
        } else {
            tas::assemble_object(text, Path::new(""))
        };
        let object = made.unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let text_of = object.to_text(&format!("Assembled by tas from {name}."));
        files.push(((*name).to_owned(), text.clone().into_bytes()));
        files.push((format!("{name}.want"), text_of.into_bytes()));
        let flag = if debug { "-g " } else { "" };
        writeln!(
            script,
            "tas {flag}-o out {name} && cmp out {name}.want && echo {name}"
        )
        .unwrap();
        writeln!(wanted, "{name}").unwrap();
    }
    assert_eq!(run(&files, &script), wanted);
}

fn root(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every group of instructions, and the traps.
#[test]
fn tas_assembles_the_conformance_suite() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformance");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| Path::new(n).extension().is_some_and(|e| e == "s"))
        .collect();
    names.sort();
    assert!(names.len() > 15, "{names:?}");
    let sources: Vec<(&str, String)> = names
        .iter()
        .map(|n| (n.as_str(), root(&format!("conformance/{n}"))))
        .collect();
    compare(&sources, false);
}

/// Programs that people wrote: macros, sections, control registers and relocations.
#[test]
fn tas_assembles_the_system() {
    let sources = [
        ("firmware.s", "firmware/firmware.s"),
        ("start.s", "os/kernel/start.s"),
        ("sys.s", "os/user/lib/sys.s"),
        ("crt0.s", "os/user/lib/crt0.s"),
        ("rt.s", "tricc/runtime/rt.s"),
        ("hello.s", "tas/examples/hello.s"),
        ("fib.s", "tas/examples/fib.s"),
    ]
    .map(|(name, path)| (name, root(path)));
    compare(&sources, true);
}

/// A program with errors, one line for each, and what `tas` says of it.
#[test]
fn tas_says_what_is_wrong() {
    let lines = [
        "FOO a0",
        "ADDI a0, a0",
        "x: x: NOP",
        "J nowhere",
        "ADDI a0, a0, 7174454",
        "B3 a0, a0, 122, 1, 1",
        ".word x + x",
        ".word 3 * x",
        ".tryte x",
        ".tryte 9842",
        ".align 5",
        ".org",
        ".global y",
        "LI a0, N",
        ".equ N, 3",
        ".equ N, 4",
        ".section .code.f",
        ".section .text.9",
        ".loc 7",
        ".loc -1, \"a\"",
        ".octet 256, 1",
        ".o16 65536",
        ".o32 -2147483649",
        ".o64 18446744073709551616",
        ".word 0t1T2",
        ".word 0h9Q",
        ".word 'ab'",
        ".asciz \"\\q\"",
        ".ascii 5",
        ".ascii \"open",
        "ADD a0, a1, 5",
        "ADDI a0, 5, a1",
        "LW a0, a1",
        "LW a0, 4",
        "SW a0, 8(9)",
        "LR.W a0, 3(a1)",
        "CSRRW a0, 5, a1",
        "CSRRW a0, mstatus, 5",
        "NOP a0",
        "RET 5",
        "FADD f1, a0, f2",
        "LUI a0, %lo(x)",
        "LUI a0, 200000000",
        "ADDI a0, a0, %hi(x)",
        "ADDI a0, a0, (3",
        "ADDI a0, a0, 3 +",
        ".word 1 / 0",
        ".word 1, , 2",
        ".macro m a",
        "NOP \\a",
        ".endm",
        "m",
        "m 1, 2",
        "m 3",
        ".endm",
        ".include \"nowhere.s\"",
        ".include 5",
        ".tfloat x",
        ".space -1",
        ".frob 3",
        "@",
        ".bss",
        "NOP",
        ".word 1",
        ".text",
    ];
    let mut files = Vec::new();
    let mut wanted = String::new();
    let mut script = String::new();
    let mut add = |name: String, text: String| {
        match tas::assemble_object(&text, Path::new("")) {
            Err(errors) => {
                for e in errors {
                    let line = e.line.expect("a line");
                    writeln!(wanted, "{name}:{line}: error: {}", e.message).unwrap();
                }
            }
            Ok(_) => writeln!(wanted, "{name} is right").unwrap(),
        }
        writeln!(script, "tas -o /dev/null {name} && echo {name} is right").unwrap();
        files.push((name, text.into_bytes()));
    };
    // Macros and files are read before the rest, which waits until they are right.
    let (before, after): (Vec<&str>, Vec<&str>) = lines.iter().partition(|l| {
        ["m", ".i", "NOP \\", ".e"].iter().any(|p| l.starts_with(p)) && !l.starts_with(".equ")
            || l.starts_with(".macro")
    });
    add("macros.s".to_owned(), before.join("\n") + "\n");
    add("rest.s".to_owned(), after.join("\n.align\n") + "\n");
    add("open.s".to_owned(), ".macro m\nNOP\n".to_owned());
    add("org.s".to_owned(), "NOP\n.org 2\n".to_owned());
    add("odd.s".to_owned(), ".tryte 1\nNOP\n".to_owned());
    // The host has a number for this error too.
    let wanted = wanted.replace(" (os error 2)", "");
    script.push_str("true\n");
    assert_eq!(run(&files, &script), wanted);
}

/// The assembly of a C program.
fn assembly(name: &str, source: &str) -> String {
    let options = tricc::Options {
        include_dirs: vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("user/include")],
        debug: true,
    };
    tricc::compile(name, source, &options, tricc::Stage::Asm)
        .unwrap_or_else(|e| panic!("{e}"))
        .text
}

const COUNT_C: &str = r#"
#include <stdio.h>
#include <string.h>
int counts[27];
static const char *const names[3] = { "minus", "zero", "plus" };
static int unused(void) { return printf("never\n"); }
int count(const char *s);
int pick(void);
int main(int argc, char **argv) {
    double half = 0.5;
    for (int i = 1; i < argc; i++)
        counts[count(argv[i]) % 27] += i;
    for (int i = 0; i < 27; i++)
        if (counts[i]) printf("%s %d %d %.2f\n", names[i % 3], i, counts[i], counts[i] * half);
    printf("%d\n", pick());
    return argc > 9 ? unused() : 0;
}
"#;

/// Every kind of relocation that a compiler does not make.
const PICK_S: &str = "        .global pick
        .section .text.pick
pick:   LUI     t0, %hi(third)
        FLW     f1, %lo(third)(t0)
        LUI     t0, %hi(kept)
        FSW     f1, %lo(kept)(t0)
        LUI     t0, %hi(number + 3)
        LW      a0, %lo(number + 3)(t0)
        RET
        .rodata
third:  .tfloat 0.25
number: .word pick, 81
        .o32 0, 1
        .word far
        .section .data.far
far:    .o64 -1, kept
        .o32 kept
        .section .bss.kept
kept:   .space 3
";

/// The linker makes the same program, and it runs.
#[test]
fn tld_links_what_tld_does() {
    let parts = [
        ("count.s", assembly("count.c", COUNT_C)),
        (
            "length.s",
            assembly(
                "length.c",
                "#include <string.h>\nint calls = 2;\nint count(const char *s) { calls++; return (int)strlen(s) + calls; }\n",
            ),
        ),
        ("pick.s", PICK_S.to_owned()),
        ("crt0.s", root("os/user/lib/crt0.s")),
    ];
    let inputs: Vec<tld::Input> = parts
        .iter()
        .map(|(name, text)| tld::Input {
            name: (*name).to_owned(),
            object: tas::assemble_object(text, Path::new("")).unwrap(),
        })
        .collect();
    let libc = &tos::libraries().unwrap()[0].library.stub;
    let link = |inputs: &[tld::Input]| {
        let kept = tld::collect_with(inputs, &[libc]);
        tld::link_exec_with(&kept, tos::USER_BASE, &[libc])
    };
    let mut files: Vec<(String, Vec<u8>)> = parts
        .iter()
        .map(|(n, t)| ((*n).to_owned(), t.clone().into_bytes()))
        .collect();
    files.push(("want".to_owned(), link(&inputs).unwrap().to_octets()));
    let output = run(
        &files,
        "tas -o count.tob count.s && tas -o length.tob length.s && tas -o pick.tob pick.s\n\
         tld -l libc -o count count.tob length.tob pick.tob /usr/lib/crt0.tob && cmp count want && echo same\n\
         ./count one three eleven; ls -l count | cat\n\
         tld -l libc count.tob\n\
         tld count.tob length.tob length.tob crt0.s\n\
         tld count.tob length.tob length.tob /usr/lib/crt0.tob\n\
         tld -l libc -t 5 count.tob; tld -l libm count.tob; tld; echo $?\n",
    );
    assert_eq!(output, include_str!("tools/link.out"));
}

/// Programs of lines that are taken from others and spoiled: both assemblers must make
/// the same of them, or find errors in the same lines.
#[test]
fn tas_reads_spoiled_programs_alike() {
    let pool: Vec<String> = [
        "conformance/control.s",
        "conformance/memory.s",
        "conformance/shift.s",
        "conformance/real.s",
        "firmware/firmware.s",
        "os/user/lib/sys.s",
        "tas/examples/fib.s",
    ]
    .iter()
    .flat_map(|p| root(p).lines().map(str::to_owned).collect::<Vec<_>>())
    .filter(|l| !l.trim().is_empty() && !l.trim().starts_with(';'))
    .collect();
    let mut state = std::env::var("SEED").map_or(20_261_228_u64, |s| s.parse().unwrap());
    let mut below = |n: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % n
    };
    let marks: Vec<char> = " ,()+-*/%&|^~:;\"'\\@.#0123TZthax_\t".chars().collect();
    let mut files = Vec::new();
    let mut script = String::new();
    let mut wanted = String::new();
    for n in 0..60 {
        let mut text = String::new();
        let mut count = 0;
        while count < 12 {
            let mut line: Vec<char> = pool[below(pool.len())].chars().collect();
            if below(2) == 0 {
                let at = below(line.len());
                match below(3) {
                    0 => line[at] = marks[below(marks.len())],
                    1 => line.insert(at, marks[below(marks.len())]),
                    _ => drop(line.remove(at)),
                }
            }
            let line = String::from_iter(line) + "\n";
            // Every other program has only lines that are right by themselves.
            if n % 2 == 1 && tas::assemble_object(&line, Path::new("")).is_err() {
                continue;
            }
            text.push_str(&line);
            count += 1;
        }
        let name = format!("m{n}.s");
        match tas::assemble_object(&text, Path::new("")) {
            Ok(o) => {
                writeln!(wanted, "{name} same").unwrap();
                files.push((
                    format!("{name}.want"),
                    o.to_text(&format!("Assembled by tas from {name}."))
                        .into_bytes(),
                ));
            }
            Err(errors) => {
                for e in errors {
                    writeln!(
                        wanted,
                        "{name}:{}: error: {}",
                        e.line.unwrap_or(0),
                        e.message
                    )
                    .unwrap();
                }
            }
        }
        writeln!(
            script,
            "tas -o out {name} && cmp out {name}.want && echo {name} same"
        )
        .unwrap();
        files.push((name, text.into_bytes()));
    }
    script.push_str("true\n");
    let output = run(&files, &script);
    // The two say these in words of their own.
    let alike = |text: &str| -> Vec<String> {
        text.replace(r"'\\'", r"'\'")
            .lines()
            .map(|l| {
                let large =
                    l.ends_with("the value is too large") || l.ends_with("does not fit a word");
                let place = l.split(' ').next().unwrap_or("");
                if large {
                    format!("{place} too large")
                } else {
                    l.to_owned()
                }
            })
            .collect()
    };
    assert_eq!(alike(&output).join("\n"), alike(&wanted).join("\n"));
}
