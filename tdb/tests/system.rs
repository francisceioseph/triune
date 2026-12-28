//! The debugger over Triune OS, with a bug planted in a copy of its kernel.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use tdb::debugger::Debugger;
use tdb::session::Session;
use tdb::view::Maps;
use tisa::image::Image;
use tisa::{Reg, Word};
use tos::mkfs::Fs;
use tvm::bus::Bus;

/// The mistake: a name of 15 characters has room for the 0 that ends it, but this
/// puts one after the room, over the process group.
const RIGHT: &str = "    strncpy_k(p->name, name, 16);\n";
const WRONG: &str = "    strncpy_k(p->name, name, 16);\n    p->name[16] = 0;  /* it ends */\n";

fn all<T>(r: Result<T, Vec<String>>) -> T {
    r.unwrap_or_else(|e| panic!("{}", e.join("\n")))
}

/// Writes `text` to the file `path` in `dir`, and makes the folders to it.
fn write(dir: &Path, path: &str, text: impl AsRef<[u8]>) {
    let path = dir.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A copy of the kernel's sources in `dir`, with the mistake.
fn plant(dir: &Path) {
    for entry in fs::read_dir(tos::os_dir().join("kernel")).unwrap() {
        let path = entry.unwrap().path();
        let mut text = fs::read_to_string(&path).unwrap();
        if path.ends_with("exec.c") {
            assert!(
                text.contains(RIGHT),
                "exec.c has changed: plant it elsewhere"
            );
            text = text.replace(RIGHT, WRONG);
        }
        write(dir, &path.file_name().unwrap().to_string_lossy(), text);
    }
}

/// What `tos` writes, with few programs: with the kernel as it is in `right`, and
/// with the mistake in `planted`.
fn built(name: &str) -> PathBuf {
    static CELL: OnceLock<PathBuf> = OnceLock::new();
    let root = CELL.get_or_init(|| {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("tdb");
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        let mut add = |path: String, text: String| files.push((path, text.into_bytes()));
        for l in all(tos::libraries()) {
            add(
                format!("maps/lib/{}.map", l.library.stub.name),
                l.map.to_string(),
            );
        }
        let mut fs = Fs::new(2187, 100);
        fs.add_device("/dev/console", 1).unwrap();
        tos::add_terminals(&mut fs).unwrap();
        fs.mkdir("/tmp").unwrap();
        all(tos::add_libraries(&mut fs));
        for name in ["init", "sh", "sleep", "echo"] {
            let program = all(tos::program(name));
            let path = format!("bin/{name}");
            fs.add_file(&format!("/{path}"), &program.to_octets())
                .unwrap();
            let map = all(tos::program_map(name));
            add(format!("maps/{path}.map"), map.to_string());
        }
        add("firmware.tim".into(), all(tos::firmware()).to_string());
        files.push(("disk.img".into(), fs.image().unwrap()));
        let sources = root.join("kernel");
        plant(&sources);
        for (name, sources) in [
            ("right", tos::os_dir().join("kernel")),
            ("planted", sources),
        ] {
            let dir = root.join(name);
            for (path, text) in &files {
                write(&dir, path, text);
            }
            let (kernel, map) = all(tos::kernel_of(&sources));
            write(&dir, "kernel.tim", kernel.to_string());
            write(&dir, "maps/kernel.map", map.to_string());
        }
        root
    });
    root.join(name)
}

fn session(dir: &Path, harts: usize) -> Session {
    let image = |n: &str| Image::parse(&fs::read_to_string(dir.join(n)).unwrap()).unwrap();
    let disk = fs::read(dir.join("disk.img")).unwrap();
    let (firmware, kernel) = (image("firmware.tim"), image("kernel.tim"));
    Session::start(&firmware, &kernel, &disk, harts, Word::ZERO).unwrap()
}

fn debugger(name: &str) -> Debugger {
    let dir = built(name);
    let maps = Maps::open(&dir.join("maps")).unwrap();
    Debugger::new(session(&dir, 1), maps)
}

/// Does `commands`, and returns what the last one says.
fn after(d: &mut Debugger, commands: &[&str]) -> String {
    let mut last = String::new();
    for c in commands {
        last = d.command(c).unwrap();
    }
    last
}

/// Whether `text` has all of `parts`, in their order.
fn has(text: &str, parts: &[&str]) {
    let mut rest = text;
    for p in parts {
        let Some(at) = rest.find(p) else {
            panic!("{p:?} is not in its place:\n{text}");
        };
        rest = &rest[at + p.len()..];
    }
}

/// Everything that the machine is, as one number.
fn state(s: &Session) -> u64 {
    let mut h = DefaultHasher::new();
    let machine = s.system();
    for hart in machine.harts() {
        hart.pc().hash(&mut h);
        for r in (-13..=13).filter_map(Reg::new) {
            hart.regs.get(r).hash(&mut h);
        }
    }
    let ram = machine.board().ram();
    let first = i64::from(tvm::machine::RAM_BASE);
    let mut size = 0;
    while let Some(t) = Word::new((first + size).into()).and_then(|w| ram.read(w).ok()) {
        t.hash(&mut h);
        size += 1;
    }
    assert!(size > 1_000_000, "{size}");
    s.output().hash(&mut h);
    h.finish()
}

/// The system shows its prompt and answers nothing. Where it goes round tells what
/// it compares, and `who` tells which instruction made that wrong.
#[test]
fn a_wrong_value_leads_to_who_wrote_it() {
    let mut d = debugger("planted");
    let said = after(&mut d, &["c 6000000", "type echo hello\\n", "c 9000000"]);
    has(&said, &["for sh (process 2)"]);
    assert!(!said.contains("hello"), "{said}");
    let said = after(&mut d, &["b may_use", "c"]);
    has(
        &said,
        &["stop 1", "for sh (process 2)", "may_use at tty.c:"],
    );
    has(&after(&mut d, &["p console.foreground"]), &["2"]);
    assert_eq!(after(&mut d, &["p procs[1].pgid"]), "0\n");
    let who = after(&mut d, &["who procs[1].pgid"]);
    let line = "p->name[16] = 0;";
    has(
        &who,
        &[
            "procs[1].pgid: 2 becomes 0",
            "for sh (process 2)",
            "kexec+",
            "exec.c:",
            line,
        ],
    );
    let calls = [
        "exec.c:",
        "sys_execve+",
        "syscall+",
        "usertrap+",
        "uservec+",
    ];
    has(&after(&mut d, &["bt"]), &calls);
    // And once more: the instruction that had it right.
    let who = after(&mut d, &["who procs[1].pgid"]);
    has(
        &who,
        &[
            "0 becomes 2",
            "for init",
            "sys_setsid+",
            "p->pgid = p->pid;",
        ],
    );
    has(
        &after(&mut d, &["bt"]),
        &["usertrap+", "init!setsid+", "init!main+"],
    );
}

/// The command itself, with its commands from a file.
#[test]
fn the_command_reads_a_script() {
    let mut tdb = Command::new(env!("CARGO_BIN_EXE_tdb"))
        .args(["--harts", "3"])
        .arg(built("right"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let script = b"c\ntype echo out\\n\nc\ninfo\nq\nc\n";
    tdb.stdin.take().unwrap().write_all(script).unwrap();
    let out = tdb.wait_with_output().unwrap();
    assert!(out.status.success());
    let said = String::from_utf8(out.stdout).unwrap();
    has(
        &said,
        &[
            "(tdb) c\n",
            "| / $ ",
            "machine waits",
            "| out",
            "hart 2: ",
            "(tdb) q\n",
        ],
    );
    assert!(said.ends_with("(tdb) q\n"), "{said}");
    let out = Command::new(env!("CARGO_BIN_EXE_tdb"))
        .arg("/none")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    has(
        &String::from_utf8(out.stderr).unwrap(),
        &["`tos /none` builds it"],
    );
}

#[test]
fn steps_go_both_ways() {
    let mut d = debugger("right");
    let there = after(&mut d, &["c", "type echo one two\\n", "b echo!main", "c"]);
    has(&there, &["stop 1", "echo (process 3)", "main at echo.to:"]);
    has(&after(&mut d, &["p $a0"]), &["3"]);
    let mut places = vec![d.command("p $pc").unwrap()];
    for _ in 0..4 {
        d.command("n").unwrap();
        places.push(d.command("p $pc").unwrap());
    }
    places.dedup();
    assert_eq!(places.len(), 5, "{places:?}");
    for place in places.iter().rev().skip(1) {
        d.command("rn").unwrap();
        assert_eq!(d.command("p $pc").unwrap(), *place);
    }
    // Into the library, out of it, and to a place by its time.
    let inside = after(&mut d, &["b libc!write", "c"]);
    has(&inside, &["stop 2", "write at syscalls.c:"]);
    let at = d.session().now();
    has(
        &after(&mut d, &["bt"]),
        &["libc!write", "echo!main", "libc!__start"],
    );
    let out = after(&mut d, &["fin"]);
    has(&out, &["one two"]);
    assert!(!out.contains("write at"), "{out}");
    has(&after(&mut d, &["rc"]), &["stop 2", "write at syscalls.c:"]);
    assert_eq!(d.session().now(), at);
    has(&after(&mut d, &["rc"]), &["stop 1", "main at echo.to:"]);
    // Another past: what was typed after is gone.
    let said = after(&mut d, &["d", "goto 1", "rc"]);
    has(&said, &["the beginning", "event 0"]);
    let said = after(&mut d, &["c", "c"]);
    assert!(!said.contains("p $a0"), "{said}");
}

#[test]
fn watches_and_mistakes() {
    let mut d = debugger("right");
    let said = after(&mut d, &["watch procs[1].pid", "c"]);
    has(&said, &["after procs[1].pid changes", "kernel", "proc.c:"]);
    has(&after(&mut d, &["p procs[1].pid"]), &["2"]);
    has(&after(&mut d, &["rc", "p procs[1].pid"]), &["0"]);
    for (command, says) in [
        ("p nothing", "nothing is not declared"),
        ("p procs[1].pid = 7", "changes nothing"),
        ("p *(word *)-1", "nothing is at"),
        ("b nowhere", "is no place"),
        ("b none!main", "there is no program or library"),
        ("d 9", "there is no stop 9"),
        ("hart 4", "from 0"),
        ("jump", "no command"),
        ("type a\\q", "after \\"),
        ("p/t 6", "0t1T0"),
        ("p/x 6", "0h6"),
        ("p sizeof(word) * 7", "21"),
    ] {
        has(&d.command(command).unwrap(), &[says]);
    }
    assert!(d.command("q").is_none());
}

/// A run in pieces, with copies between them and ways back, is the run in one go.
#[test]
fn pieces_make_the_same_run() {
    // Harts that wait in turn make more events.
    for (harts, end) in [(1, 14_000_000), (3, 40_000_000)] {
        let keys = |s: &mut Session| {
            s.advance(6_500_000).unwrap();
            s.type_keys(b"sleep 0 & echo a | sh -c 'read x; echo $x$x'\n");
        };
        let mut one = session(&built("right"), harts);
        keys(&mut one);
        one.advance(end - one.now()).unwrap();
        let text = String::from_utf8_lossy(&one.output()).into_owned();
        assert!(text.contains("aa"), "{harts} harts: {text}");
        let mut many = session(&built("right"), harts);
        keys(&mut many);
        let mut seed = 7_u64;
        let mut some = |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % n
        };
        while many.now() < end {
            let step = some(500_000).min(end - many.now());
            many.advance(step).unwrap();
            if some(4) == 0 {
                let back = some(300_000).min(many.now());
                many.go(many.now() - back).unwrap();
            }
            for _ in 0..some(300).min(end - many.now()) {
                many.advance(1).unwrap();
            }
        }
        assert_eq!(state(&one), state(&many), "{harts} harts");
        many.go(6_600_000).unwrap();
        let mut again = session(&built("right"), harts);
        keys(&mut again);
        again.advance(6_600_000 - again.now()).unwrap();
        assert_eq!(state(&again), state(&many), "{harts} harts, back");
    }
}
