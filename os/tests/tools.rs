//! The assembler and the linker of Triune OS (ADR-0123): what they write must be what the
//! Rust ones write, octet by octet. And its C compiler (ADR-0124): its programs must do
//! what those of `tricc` do.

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
    run_in(RAM, files, script)
}

/// As [`run`], with RAM of `ram` trytes.
fn run_in(ram: usize, files: &[(String, Vec<u8>)], script: &str) -> String {
    let mut fs = Fs::new(3000, 300);
    fs.add_device("/dev/console", 1).unwrap();
    fs.mkdir("/tmp").unwrap();
    tos::add_libraries(&mut fs).unwrap();
    tos::add_link_files(&mut fs).unwrap();
    tos::add_headers(&mut fs).unwrap();
    for name in [
        "init", "sh", "tas", "tld", "cc", "cmp", "rm", "grep", "head", "cat", "echo", "ls", "true",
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
        Config { ram_size: ram },
        &firmware,
        Some(&kernel),
        &b"cd /t; sh script; exit\n"[..],
        Vec::new(),
    )
    .expect("boots");
    system.attach_disk(Disk::new(Box::new(Cursor::new(fs.image().unwrap()))).expect("a disk"));
    let stop = system
        .run(Some(if std::env::var("DEV").is_ok() {
            9 * LIMIT
        } else {
            LIMIT
        }))
        .expect("no host I/O error");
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

/// The programs of C in `tests/tools`, made here by `tricc` and there by `cc`, write the
/// same.
#[test]
fn cc_makes_the_same_programs() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tools");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| Path::new(n).extension().is_some_and(|e| e == "c") && n != "library.c")
        .collect();
    names.sort();
    let mut files = vec![("print.h".to_owned(), root("os/tests/tools/print.h").into())];
    let mut script = String::new();
    let mut wanted = String::new();
    for name in &names {
        let path = dir.join(name);
        let want = tos::c_program(std::slice::from_ref(&path))
            .unwrap_or_else(|e| panic!("{}", e.join("\n")));
        files.push((name.clone(), std::fs::read(&path).unwrap()));
        files.push((format!("{name}.want"), want.to_octets()));
        writeln!(
            script,
            "cc -o out {name} && ./{name}.want >want; echo $? >>want"
        )
        .unwrap();
        writeln!(
            script,
            "./out >got; echo $? >>got; cmp got want && echo {name}; rm out"
        )
        .unwrap();
        writeln!(wanted, "{name}").unwrap();
    }
    assert_eq!(run(&files, &script), wanted);
}

/// A good part of the C library, made by `cc` and linked into the program, does what the
/// one of `tricc` does: it gets the names of its functions before the shared one.
#[test]
fn cc_makes_the_library() {
    let mut files = vec![(
        "library.c".to_owned(),
        root("os/tests/tools/library.c").into(),
    )];
    let mut script = String::from("cc -c library.c && cc -o plain library.tob && ./plain >want\n");
    let parts = ["crypt", "fnmatch", "getopt", "regex", "stdlib", "string"];
    for name in parts {
        let path = format!("{name}.c");
        files.push((path.clone(), root(&format!("os/user/lib/{path}")).into()));
        writeln!(script, "cc -c {path}").unwrap();
    }
    let own = root("os/user/lib/thread.h").into();
    files.push(("thread.h".to_owned(), own));
    let objects = parts.map(|n| n.to_owned() + ".tob").join(" ");
    writeln!(script, "cc -o whole library.tob {objects} && ./whole >got").unwrap();
    script.push_str("cmp got want && head -n 2 got\n");
    let wanted = "xxababcd ~ (a|b)*c: 2-7 5-6 -1--1 -1--1\nword-123 ~ ^([a-z]+)-([0-9]{2,3})$: 0-8 0-4 5-8 -1--1\n";
    assert_eq!(run_in(3 * RAM, &files, &script), wanted);
}

/// Programs with one error each, in the line after the comment that says it.
#[test]
fn cc_says_what_is_wrong() {
    let text = root("os/tests/tools/errors.txt");
    let mut files = Vec::new();
    let mut script = String::new();
    let mut wanted = String::new();
    for (i, part) in text.split("\n//: ").skip(1).enumerate() {
        let (message, program) = part.split_once('\n').unwrap();
        let line = program
            .lines()
            .position(|l| l.contains("// here"))
            .map_or(1, |n| n + 1);
        files.push((format!("e{i}.c"), program.as_bytes().to_vec()));
        writeln!(script, "cc -c e{i}.c").unwrap();
        writeln!(wanted, "e{i}.c:{line}: error: {message}").unwrap();
    }
    script.push_str("cc none.c; cc e0.x; cc; echo\n");
    wanted.push_str("cc: none.c: No such file or directory\n");
    wanted.push_str("cc: e0.x: not a file of C, of assembly or an object\n");
    wanted.push_str("usage: cc [-cgES] [-D NAME[=TEXT]]... [-I FOLDER]... [-o OUTPUT] FILE...\n\n");
    assert_eq!(run(&files, &script), wanted);
}

/// The preprocessor, and the lines that -g keeps.
#[test]
fn cc_does_a_part_of_the_work() {
    let files = [
        ("p.c", "#include \"p.h\"\n#define F(x, ...) #x x##1 __VA_ARGS__\nF(a, b, c) LONG F(\"s\\n\" d) DEEP(DEEP(2))\n#if defined LONG && !(NONE + 0)\n__LINE__ __FILE__\n#elif 1\nno\n#else\nno\n#endif\nEXTRA\n"),
        ("sub/p.h", "#ifndef P\n#define P\n#include <p.h>\n#define LONG one \\\n  two\n#define DEEP(x) (x + 1)\n#endif\n"),
        ("g.c", "int twice(int n) {\n    return 2 *\n        n;\n}\nint main(void) {\n    return twice(3);\n}\n"),
    ]
    .map(|(n, t)| (n.to_owned(), t.as_bytes().to_vec()));
    let script = "cc -E -I sub -DEXTRA=extra p.c
cc -g -c g.c && cat g.tob | grep '^line'
cc -S g.c && tas -o h.tob g.s && cc -o h h.tob; ./h; echo $?
cc -g -o g g.c; ./g; echo $?
";
    let wanted = r#""a" a1 b , c one two "\"s\\n\" d" "s\n" d1 ( ( 2 + 1 ) + 1 )
5 "p.c"
extra
line .text.twice 0 0 1
line .text.twice 15 0 2
line .text.main 0 0 5
line .text.main 12 0 6
6
6
"#;
    assert_eq!(run(&files, script), wanted);
}

/// Makes programs of C that say what they computed. No value depends on what C leaves
/// open: the order of operands, a shift that is too long, a division by zero.
struct Maker {
    state: u64,
    text: String,
    depth: usize,
}

/// The variables that expressions read, with the places that statements write.
const PLACES: [&str; 14] = [
    "b0",
    "c0",
    "s0_",
    "h0",
    "i0",
    "u0",
    "l0",
    "w0",
    "a[(i0 & 7)]",
    "p->c",
    "p->l",
    "(*q)",
    "x",
    "y",
];
const TERNARY: [&str; 4] = ["rr", "e0", "k0", "p->t"];

impl Maker {
    fn pick(&mut self, n: usize) -> usize {
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.state >> 33).unwrap() % n
    }

    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.pick(of.len())]
    }

    /// An expression of a binary type.
    fn binary(&mut self, depth: usize) -> String {
        if depth == 0 {
            return match self.pick(4) {
                0 => self
                    .one(&[
                        "0",
                        "1",
                        "-1",
                        "7",
                        "255",
                        "-128",
                        "65535",
                        "2147483647",
                        "(-2147483647 - 1)",
                        "4294967295u",
                        "3000000000l",
                        "-9223372036854775807l",
                        "18446744073709551615ul",
                        "'z'",
                    ])
                    .to_owned(),
                _ => self.one(&PLACES).to_owned(),
            };
        }
        let a = self.binary(depth - 1);
        let less = self.pick(depth);
        let b = self.binary(less);
        match self.pick(16) {
            0..=4 => {
                let op = self.one(&["+", "-", "*", "&", "|", "^"]);
                format!("({a} {op} {b})")
            }
            5 => {
                let op = self.one(&["/", "%"]);
                format!("({a} {op} (({b}) == 0 || ({b}) == -1 ? 3 : ({b})))")
            }
            6 => {
                let op = self.one(&["<<", ">>"]);
                format!("({a} {op} (({b}) & 31))")
            }
            7 | 8 => {
                let op = self.one(&["<", ">", "<=", ">=", "==", "!="]);
                format!("({a} {op} {b})")
            }
            9 => {
                let op = self.one(&["&&", "||"]);
                format!("({a} {op} {b})")
            }
            10 => {
                let c = self.binary(less);
                format!("({c} ? {a} : {b})")
            }
            11 => {
                let op = self.one(&["-", "~", "!", "+"]);
                format!("({op} {a})")
            }
            12 | 13 => {
                let t = self.one(&[
                    "char",
                    "signed char",
                    "short",
                    "unsigned short",
                    "int",
                    "unsigned",
                    "long",
                    "unsigned long",
                    "_Bool",
                ]);
                format!("(({t}){a})")
            }
            14 => {
                let t = self.ternary(depth - 1);
                let to = self.one(&["int", "long", "unsigned long", "unsigned char"]);
                format!("(({to}){t})")
            }
            _ => format!("mix({a}, {b}, {less})"),
        }
    }

    /// An expression of `__tword`, or of a narrower ternary type.
    fn ternary(&mut self, depth: usize) -> String {
        if depth == 0 {
            return self
                .one(&[
                    "rr", "e0", "k0", "p->t", "0t1T0", "0t1TT01T", "0hL", "tw(5)",
                ])
                .to_owned();
        }
        let a = self.ternary(depth - 1);
        let less = self.pick(depth);
        let b = self.ternary(less);
        match self.pick(9) {
            0..=3 => {
                let op = self.one(&["+", "-", "*", "&", "|", "^"]);
                format!("({a} {op} {b})")
            }
            4 => {
                let op = self.one(&["/", "%"]);
                format!("({a} {op} ({b} == 0 ? 0t11 : {b}))")
            }
            5 => {
                let op = self.one(&["<<", ">>"]);
                format!("({a} {op} {less})")
            }
            6 => {
                let t = self.one(&["__trit", "__tryte", "__tword"]);
                format!("(({t}){a})")
            }
            7 => format!("(- {a})"),
            _ => {
                let n = self.binary(depth - 1);
                format!("((__tword){n})")
            }
        }
    }

    fn line(&mut self, text: &str) {
        for _ in 0..=self.depth {
            self.text.push_str("    ");
        }
        self.text.push_str(text);
        self.text.push('\n');
    }

    fn statement(&mut self, deep: usize) {
        let e = self.binary(2);
        let place = self.one(&PLACES);
        match self.pick(if deep == 0 { 6 } else { 10 }) {
            0 | 1 => {
                let more = self.binary(3);
                self.line(&format!("{place} = {more};"));
            }
            2 => {
                let op = self.one(&["+=", "-=", "*=", "&=", "|=", "^="]);
                self.line(&format!("{place} {op} {e};"));
            }
            3 => {
                let to = self.one(&["++", "--"]);
                let other = self.one(&["i0", "l0", "u0", "x", "c0"]);
                if other != place && !place.contains("i0") {
                    self.line(&format!("{other} = {place}{to};"));
                } else {
                    self.line(";");
                }
            }
            4 => {
                let to = self.one(&TERNARY);
                let t = self.ternary(3);
                self.line(&match to {
                    "rr" => format!("rr = (__trit){t};"),
                    "e0" | "p->t" => format!("{to} = (__tryte){t};"),
                    _ => format!("k0 = {t};"),
                });
            }
            5 => {
                let n = self.pick(8);
                self.line(&format!(
                    "q = {};",
                    if n == 0 {
                        "&i0".into()
                    } else {
                        format!("a + {n}")
                    }
                ));
            }
            6 | 7 => {
                self.line(&format!("if ({e}) {{"));
                self.block(deep - 1);
                if self.pick(2) == 0 {
                    self.line("} else {");
                    self.block(deep - 1);
                }
                self.line("}");
            }
            8 => {
                let n = format!("n{}", self.depth);
                let most = 1 + self.pick(4);
                self.line(&format!("for (int {n} = 0; {n} < {most}; {n}++) {{"));
                self.block(deep - 1);
                let leave = self.one(&["break", "continue"]);
                let when = self.binary(1);
                self.line(&format!("    if ({when}) {leave};"));
                self.block(deep - 1);
                self.line("}");
            }
            _ => {
                self.line(&format!("switch (({e}) & 15) {{"));
                let mut next = self.pick(4);
                while next < 16 {
                    self.line(&format!("case {next}:"));
                    self.block(deep - 1);
                    if self.pick(3) > 0 {
                        self.line("    break;");
                    }
                    next += 1 + self.pick(5);
                }
                self.line("default:");
                self.block(deep - 1);
                self.line("}");
            }
        }
    }

    fn block(&mut self, deep: usize) {
        self.depth += 1;
        for _ in 0..=self.pick(3) {
            self.statement(deep);
        }
        self.depth -= 1;
    }

    fn program(seed: u64) -> String {
        let mut m = Self {
            state: seed,
            text: String::from(
                "#include <stdio.h>
struct s { char c; long l; __tryte t; int z[3]; };
_Bool b0; char c0 = 200; signed char d0 = -5; short s0_ = -300; unsigned short h0 = 60000;
int i0 = 7; unsigned u0 = 4000000000u; long l0 = -5000000000l; unsigned long w0 = 1ul << 63;
__trit rr = 0tT; __tryte e0 = 0t1TT; __tword k0 = 0t1T0T1T0T1;
int a[8] = { 1, -2, 3, [6] = 1000000 };
struct s one = { 'a', -1, 0t1T };
static __tword tw(int n) { return n * 3; }
static long mix(long a, int b, unsigned short c) { return a ^ ((long)b << 20) ^ c; }
static void show(const char *where) {
    printf(\"%s %d %d %d %d %d %d %u %ld %lu\", where, b0, c0, d0, s0_, h0, i0, u0, l0, w0);
    printf(\" %ld %ld %ld\", (long)(__tword)rr, (long)(__tword)e0, (long)k0);
    for (int i = 0; i < 8; i++) printf(\" %d\", a[i]);
    printf(\" %d %ld %ld\\n\", one.c, one.l, (long)(__tword)one.t);
}
",
            ),
            depth: 0,
        };
        for f in 0..8 {
            let types = ["int", "long", "unsigned char", "unsigned", "short"];
            let (tx, ty) = (m.one(&types), m.one(&types));
            writeln!(m.text, "static {tx} f{f}({tx} x, int z, {ty} y, long v) {{").unwrap();
            m.text
                .push_str("    struct s *p = &one; int *q = a + (z & 7);\n");
            m.block(2);
            m.block(1);
            m.text.push_str("    return x + y - v;\n}\n");
        }
        m.text.push_str("int main(void) {\n");
        for f in 0..8 {
            let arguments: Vec<String> =
                (0..4).map(|_| m.binary(1).replace("p->", "one.")).collect();
            let given = arguments
                .join(", ")
                .replace("(*q)", "a[2]")
                .replace('x', "i0")
                .replace('y', "c0");
            let given = given.replace("mii0", "mix");
            writeln!(
                m.text,
                "    printf(\"%ld \", (long)f{f}({given})); show(\"f{f}\");"
            )
            .unwrap();
        }
        m.text.push_str("    return 0;\n}\n");
        m.text
    }
}

/// Programs that nobody would write. SEED makes others.
#[test]
fn cc_agrees_on_random_programs() {
    let seed: u64 = std::env::var("SEED").map_or(1, |s| s.parse().unwrap());
    let dir = std::env::temp_dir().join(format!("triune-cc-{}-{seed}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut files = Vec::new();
    let mut script = String::new();
    let mut wanted = String::new();
    for i in 0..4 {
        let text = Maker::program(seed * 1000 + i);
        let path = dir.join(format!("r{i}.c"));
        std::fs::write(&path, &text).unwrap();
        let want = tos::c_program(&[path]).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        files.push((format!("r{i}.c"), text.into_bytes()));
        files.push((format!("r{i}.want"), want.to_octets()));
        writeln!(
            script,
            "cc -o out r{i}.c && ./r{i}.want >want && ./out >got"
        )
        .unwrap();
        writeln!(script, "cmp got want && echo r{i}; rm -f out got want").unwrap();
        writeln!(wanted, "r{i}").unwrap();
    }
    let got = run_in(3 * RAM, &files, &script);
    assert_eq!(got, wanted, "the programs are in {}", dir.display());
    std::fs::remove_dir_all(&dir).unwrap();
}
