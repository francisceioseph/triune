//! Runs os-test, a suite of others for POSIX.1-2024, on Triune OS (milestone M25). Its
//! own harness reaches each system over ssh. This one compiles each test on the host,
//! puts many on a disk, runs them on a machine, and judges what they write as the
//! `misc/html.c` of os-test does.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use tos::mkfs::Fs;
use tvm::device::Disk;
use tvm::machine::{Config, Stop};
use tvm::platform::System;

/// How many tests a machine runs, and the instructions it gets for them.
const BATCH: usize = 40;
const LIMIT: u64 = 6_000_000_000;

/// 3¹⁵ trytes, as `tos run` has.
const RAM: usize = 14_348_907;

fn suite() -> PathBuf {
    std::env::var_os("OS_TEST").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/os-test"),
        PathBuf::from,
    )
}

/// The tests in a folder of the suite, by the path without `.c`.
fn tests_in(folder: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut left = vec![folder.to_owned()];
    while let Some(dir) = left.pop() {
        for entry in std::fs::read_dir(suite().join(&dir)).expect("a folder of os-test") {
            let entry = entry.expect("an entry");
            let path = format!("{dir}/{}", entry.file_name().to_string_lossy());
            if entry.file_type().expect("a kind").is_dir() {
                left.push(path);
            } else if let Some(name) = path.strip_suffix(".c") {
                found.push(name.to_owned());
            }
        }
    }
    found.sort();
    found
}

/// Runs `work` on each of `items`, some at a time.
fn each<T: Sync, R: Send>(items: &[T], threads: usize, work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(i) else { return };
                    let result = work(item);
                    done.lock().expect("no panic").push((i, result));
                }
            });
        }
    });
    let mut done = done.into_inner().expect("no panic");
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}

/// A disk with these programs in `/t`, where the suite has their sources, which some
/// look for beside them; `/t/list` names them.
fn disk(tests: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut fs = Fs::new(12_000, 1000);
    fs.set_time(1_798_632_000);
    for (path, major, mode) in [
        ("/dev/console", 1, 0o600),
        ("/dev/null", 4, 0o666),
        ("/dev/processes", 8, 0o444),
        ("/dev/network", 9, 0o644),
    ] {
        let device = fs.add_device(path, major).unwrap();
        fs.set_owner(device, 1000, 0);
        fs.set_mode(device, mode);
    }
    tos::add_terminals(&mut fs).unwrap();
    let tmp = fs.mkdir("/tmp").unwrap();
    fs.set_mode(tmp, 0o1777);
    let home = fs.mkdir("/home/me").unwrap();
    fs.set_owner(home, 1000, 1000);
    tos::add_libraries(&mut fs).unwrap();
    let etc = Path::new(env!("CARGO_MANIFEST_DIR")).join("root/etc");
    for name in [
        "autologin",
        "group",
        "hosts",
        "inittab",
        "passwd",
        "services",
        "shadow",
    ] {
        let text = std::fs::read(etc.join(name)).expect("a file of /etc");
        fs.add_file(&format!("/etc/{name}"), &text).unwrap();
    }
    for name in [
        "init", "login", "sh", "cat", "echo", "env", "false", "sleep", "true",
    ] {
        let exec = tos::program(name).unwrap_or_else(|e| panic!("{name}: {}", e.join("\n")));
        fs.add_file(&format!("/bin/{name}"), &exec.to_octets())
            .unwrap();
    }
    let runner = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/os_test/run_each.c");
    let runner = tos::c_program(&[runner]).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    fs.add_file("/bin/run_each", &runner.to_octets()).unwrap();
    let mut list = String::new();
    for (name, octets) in tests {
        let _ = writeln!(list, "{name}");
        fs.add_file(&format!("/t/{name}"), octets).unwrap();
        let source = std::fs::read(suite().join(format!("{name}.c"))).expect("the test");
        fs.add_file(&format!("/t/{name}.c"), &source).unwrap();
        for (i, _) in name.match_indices('/') {
            let folder = fs.mkdir(&format!("/t/{}", &name[..i])).unwrap();
            fs.set_owner(folder, 1000, 1000);
        }
    }
    fs.add_file("/t/list", list.as_bytes()).unwrap();
    fs.image().unwrap()
}

/// What each of these programs writes on a machine of its own.
fn run(tests: &[(String, Vec<u8>)]) -> BTreeMap<String, String> {
    let config = Config { ram_size: RAM };
    let mut system = System::boot(
        config,
        &tos::firmware().unwrap(),
        Some(&tos::kernel().unwrap()),
        &b"run_each; exit\n"[..],
        Vec::new(),
    )
    .expect("boots");
    system.set_harts(1);
    system.set_epoch(tisa::Word::new(1_798_632_000).expect("a word"));
    system.attach_disk(Disk::new(Box::new(Cursor::new(disk(tests)))).expect("a disk"));
    let stop = system.run(Some(LIMIT)).expect("no host I/O error");
    let output = String::from_utf8_lossy(&system.into_output()).into_owned();
    let mut found = BTreeMap::new();
    for part in output.split("\n@@@ ").skip(1) {
        let (name, text) = part.split_once('\n').unwrap_or((part, ""));
        found.insert(name.to_owned(), text.to_owned());
    }
    if stop != Stop::Exit(0) || !found.contains_key("end") {
        eprintln!(
            "a machine stopped with {stop:?} after {:?}",
            found.keys().last()
        );
    }
    found.remove("end");
    found
}

/// What came of a test: `good`, or why not.
fn judge(name: &str, result: &str) -> &'static str {
    let (first, test) = name.split_once('/').expect("a suite");
    let expected = suite().join(format!("{first}.expect"));
    let result = result.replace("\r\n", "\n");
    if result == "missing_optional\n" {
        return "good";
    }
    if !expected.is_dir() {
        return if result == "exit: 0\n" { "good" } else { "bad" };
    }
    let mut known = false;
    for entry in std::fs::read_dir(&expected).expect("a folder") {
        let entry = entry.expect("an entry");
        let file = entry.file_name().to_string_lossy().into_owned();
        let Some(rest) = file.strip_prefix(test).and_then(|r| r.strip_prefix('.')) else {
            continue;
        };
        known = true;
        if std::fs::read_to_string(entry.path()).is_ok_and(|t| t == result) {
            return if rest.starts_with("unknown.") {
                "unknown"
            } else {
                "good"
            };
        }
    }
    if known { "bad" } else { "unrated" }
}

/// The outcome of each test of `suites`, and what it said if it is not good.
fn measure(suites: &[&str]) -> BTreeMap<String, (&'static str, String)> {
    let mut names: Vec<String> = suites.iter().flat_map(|s| tests_in(s)).collect();
    if let Ok(only) = std::env::var("ONLY") {
        names.retain(|n| only.split(' ').any(|o| n.contains(o)));
    }
    // What all of them need, before any thread waits for it.
    tos::libraries().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut outcomes = BTreeMap::new();
    let mut ready = Vec::new();
    let threads = std::thread::available_parallelism().map_or(2, usize::from);
    let built = each(&names, threads, |name| {
        std::panic::catch_unwind(|| tos::c_program(&[suite().join(format!("{name}.c"))]))
            .unwrap_or_else(|_| Err(vec!["the compiler stopped".to_owned()]))
    });
    for (name, program) in names.iter().zip(built) {
        match program {
            Ok(p) => ready.push((name.clone(), p.to_octets())),
            Err(e) => {
                outcomes.insert(name.clone(), ("no program", e.join("\n")));
            }
        }
    }
    let batches: Vec<&[(String, Vec<u8>)]> = ready.chunks(BATCH).collect();
    for (batch, found) in batches.iter().zip(each(&batches, threads, |b| run(b))) {
        for (name, _) in *batch {
            let outcome = found.get(name).map_or(("lost", String::new()), |result| {
                (judge(name, result), result.clone())
            });
            outcomes.insert(name.clone(), outcome);
        }
    }
    for (name, outcome) in &mut outcomes {
        let text = std::fs::read_to_string(suite().join(format!("{name}.c"))).expect("the test");
        if outcome.0 != "good" && text.lines().any(|l| l == "/*optional*/") {
            outcome.0 = if outcome.0 == "no program" {
                "optional"
            } else {
                "good"
            };
        }
    }
    outcomes
}

/// The suites that are kept here, all but `include` and `namespace`, which only compile.
const SUITES: &str = "basic fnmatch io limits malloc paths process pty regex signal stdio udp unix";

/// The table that os/posix.md shows: for each suite how many tests are good, bad, without
/// a program because Triune OS lacks what they use, and not rated by os-test itself.
fn table(outcomes: &BTreeMap<String, (&'static str, String)>) -> String {
    let mut rows: BTreeMap<&str, [usize; 4]> = BTreeMap::new();
    for (name, (outcome, _)) in outcomes {
        let column = match *outcome {
            "good" => 0,
            "no program" => 2,
            "unknown" | "unrated" | "optional" => 3,
            _ => 1,
        };
        for row in [name.split('/').next().expect("a suite"), "~all"] {
            rows.entry(row).or_default()[column] += 1;
        }
    }
    let mut text = String::new();
    for (suite, [good, bad, none, unknown]) in rows {
        let suite = if suite == "~all" {
            "**all**".to_owned()
        } else {
            format!("`{suite}`")
        };
        let share = 100 * good / (good + bad + none).max(1);
        let _ = writeln!(
            text,
            "| {suite} | {good} | {bad} | {none} | {unknown} | {share}% |"
        );
    }
    text
}

/// Each test that is not good is in `os_test/known.txt`, and os/posix.md has the counts.
/// So neither can get worse, or better, without a change that one sees. With `REPORT`,
/// the name of a file, it writes there what each test said, and with `UPDATE` it writes
/// the list anew.
#[test]
fn no_test_gets_worse() {
    let suites = std::env::var("SUITES").unwrap_or_else(|_| SUITES.to_owned());
    let suites: Vec<&str> = suites.split(' ').collect();
    let outcomes = measure(&suites);
    if let Some(path) = std::env::var_os("REPORT") {
        let mut report = String::new();
        for (name, (outcome, said)) in &outcomes {
            let _ = writeln!(report, "### {outcome}: {name}\n{said}");
        }
        std::fs::write(path, report).expect("the report");
    }
    let mut now = String::new();
    for (name, (outcome, _)) in &outcomes {
        if !matches!(*outcome, "good" | "unknown" | "unrated" | "optional") {
            let _ = writeln!(now, "{outcome}: {name}");
        }
    }
    println!("{}", table(&outcomes));
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let list = here.join("tests/os_test/known.txt");
    if std::env::var_os("UPDATE").is_some() {
        std::fs::write(&list, &now).expect("the list");
    }
    let known = std::fs::read_to_string(&list).expect("the list");
    let of_these = |l: &&str| {
        l.split_once(": ")
            .is_some_and(|(_, name)| outcomes.contains_key(name))
    };
    let known: Vec<&str> = known.lines().filter(of_these).collect();
    let now: Vec<&str> = now.lines().collect();
    let mut changes = String::new();
    for line in now.iter().filter(|l| !known.contains(l)) {
        let name = line.split_once(": ").expect("a name").1;
        let _ = writeln!(changes, "now {line}\n{}", outcomes[name].1);
    }
    for line in known.iter().filter(|l| !now.contains(l)) {
        let _ = writeln!(changes, "no longer {line}");
    }
    assert!(changes.is_empty(), "os_test/known.txt differs:\n{changes}");
    if std::env::var_os("SUITES").is_none() && std::env::var_os("ONLY").is_none() {
        let page = std::fs::read_to_string(here.join("posix.md")).expect("os/posix.md");
        assert!(
            page.contains(&table(&outcomes)),
            "os/posix.md does not have this table"
        );
    }
}
