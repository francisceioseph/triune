//! Runs scripts that use the utilities on Triune OS and compares what they
//! write with what the utilities of GNU write (ADR-0092):
//! `os/tests/utilities/NAME.sh`, and the output and the status in `NAME.out`,
//! made by `os/tests/utilities/expect.sh`.

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::OnceLock;

use tos::mkfs::Fs;
use tvm::device::Disk;
use tvm::machine::{Config, Stop};
use tvm::platform::System;

/// No script here needs more instructions than this.
const LIMIT: u64 = 2_000_000_000;

/// RAM for the tests: 3¹⁵ trytes, 6561 pages.
const RAM: usize = 14_348_907;

/// The programs that the scripts use.
const PROGRAMS: [&str; 45] = [
    "init", "sh", "echo", "cat", "chmod", "test", "true", "false", "sort", "grep", "ls", "printf",
    "wc", "mkdir", "rm", "sed", "ln", "touch", "mv", "cp", "cut", "tr", "basename", "dirname",
    "cmp", "find", "xargs", "uniq", "head", "tail", "diff", "tar", "make", "ps", "tty", "sleep",
    "man", "more", "awk", "yes", "nice", "renice", "trace", "kill", "mkfifo",
];

/// The octets of each of `PROGRAMS`, built once for all the tests.
fn built() -> &'static [Vec<u8>] {
    static BUILT: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    BUILT.get_or_init(|| {
        PROGRAMS
            .into_iter()
            .map(|name| match tos::program(name) {
                Ok(exec) => exec.to_octets(),
                Err(e) => panic!("{name}: {}", e.join("\n")),
            })
            .collect()
    })
}

/// Runs `script` in a directory with `files`; returns what it writes and its
/// status.
fn run(script: &str, files: &[(&str, &[u8])]) -> String {
    let mut fs = Fs::new(2187, 200);
    fs.add_device("/dev/console", 1).unwrap();
    fs.add_device("/dev/null", 4).unwrap();
    fs.add_device("/dev/processes", 8).unwrap();
    fs.add_device("/dev/trace", 10).unwrap();
    fs.mkdir("/tmp").unwrap();
    tos::add_libraries(&mut fs).unwrap();
    for (name, octets) in PROGRAMS.iter().zip(built()) {
        fs.add_file(&format!("/bin/{name}"), octets).unwrap();
        let page = tos::manual_page(name).unwrap().unwrap();
        fs.add_file(&format!("/usr/share/man/{name}"), page.as_bytes())
            .unwrap();
    }
    fs.add_link("/bin/[", "/bin/test").unwrap();
    fs.add_file("/w/script", script.as_bytes()).unwrap();
    for (name, octets) in files {
        fs.add_file(&format!("/w/{name}"), octets).unwrap();
    }
    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let command = "cd /w; sh ./script 2>/dev/null; exit";
    let typed = Cursor::new(format!("{command}\n"));
    let config = Config { ram_size: RAM };
    let mut system =
        System::boot(config, &firmware, Some(&kernel), typed, Vec::new()).expect("boots");
    // 2026-01-01, after every date in the scripts.
    system.set_epoch(tisa::Word::new(1_767_225_600).unwrap());
    let disk = Cursor::new(fs.image().unwrap());
    system.attach_disk(Disk::new(Box::new(disk)).expect("a disk"));
    let stop = system.run(Some(LIMIT)).expect("no host I/O error");
    let output = String::from_utf8_lossy(&system.into_output()).into_owned();
    let Stop::Exit(status) = stop else {
        panic!("{stop:?}\n{output}");
    };
    let text = output
        .split_once(&format!("/ $ {command}\n"))
        .expect("the shell ran it")
        .1;
    format!("{text}status {status}\n")
}

/// Runs `os/tests/utilities/NAME.sh`, and compares.
fn check(name: &str) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/utilities");
    let read = |ext: &str| fs::read_to_string(dir.join(format!("{name}.{ext}"))).unwrap();
    assert_eq!(run(&read("sh"), &[]), read("out"), "{name}");
}

/// `ps`, `tty` and `man`, which know things of this system (ADR-0092).
#[test]
fn processes_terminals_and_pages() {
    let script = "sleep 100 & sleep 1\n\
                  ps -o pid,ppid,pgid,sid,tty,s,user,comm; echo $?\n\
                  ps -A -o ppid=,pid -o comm=PROGRAM | cat; ps -o comm= -p 1; ps -p 99; echo $?\n\
                  kill $!; wait; ps -p $! -o pid=; echo $?; ps -o what 2>&1\n\
                  tty; tty < /dev/null; echo $?; tty -s; echo $?\n\
                  man tty | cat; man -k TERMINAL; man none 2>&1; echo $?\n";
    let output = run(script, &[]);
    assert_eq!(output, include_str!("utilities/ps.expected"));
}

/// `trace` (ADR-0121). Addresses differ from build to build, and times from run to run.
#[test]
fn trace_says_the_calls() {
    let script = "plain() { sed -e '/brk/d' -e 's/0h[0-9A-Z]*/ADDRESS/g' -e 's/^\\[[0-9]*]/[N]/'; }\n\
                  trace echo \"a \\\"b\\\"\" 2>&1 >/dev/null | plain\n\
                  trace -o t cat /none 2> /dev/null; plain < t; trace -o t cat /dev/null; echo $?; plain < t\n\
                  trace sh -c 'true; kill -TERM $$' 2>&1 | grep -e '^\\[.*e' | plain\n\
                  trace sh -c 'kill -TERM $$' 2>&1 | grep signal | sed 's/from.*/from N/'\n\
                  trace -c cat script script 2>&1 > /dev/null | awk '$4 == \"openat\" { print $1, $2, $4 }'\n\
                  trace none 2>&1 | grep -e ^trace -e ended; trace 2>&1; trace -p 1 true 2>&1; trace -p 99 2>&1; echo $?\n\
                  ps -o calls= -o nvcsw= -o minflt= -o inblock= -p 1 | awk '{ print NF, ($1 > 0), ($2 > 0), ($3 > 0) }'\n";
    let output = run(script, &[]);
    assert_eq!(output, include_str!("utilities/trace.expected"));
}

/// `nice` and `renice` (ADR-0113).
#[test]
fn nice_and_renice() {
    let script = "nice; nice nice; nice -n 3 nice -n 4 nice; nice -n 99 nice; nice -n -5 nice\n\
                  nice -n 6 sleep 100 & sleep 1; ps -o nice,psr,comm -p $!\n\
                  renice -n 5 $!; echo $?; ps -o nice= -p $!; kill $!; wait\n\
                  renice -n 5 999 2>&1; echo $?; renice -n x 1 2>&1; echo $?\n\
                  nice -n 2 nothing 2>&1; echo $?\n";
    let output = run(script, &[]);
    assert_eq!(
        output,
        "0\n10\n7\n19\n-5\nNI PSR COMMAND\n 6   0 sleep\n0\n11\n\
         renice: 999: No such process\n1\nusage: renice -n MORE PID...\n2\n\
         nice: nothing: No such file or directory\n127\nstatus 0\n"
    );
}

/// Characters that are not ASCII (ADR-0096). The utilities of GNU that take octets
/// for characters differ, so what is expected was checked by hand.
#[test]
fn characters_of_more_than_one_octet() {
    let output = run(include_str!("utilities/characters.script"), &[]);
    assert_eq!(output, include_str!("utilities/characters.expected"));
}

/// What POSIX asks of `awk` where another one of the host differs, and what it
/// leaves open (ADR-0097). What is expected was checked by hand.
#[test]
fn awk_where_others_differ() {
    let output = run(include_str!("utilities/awk.script"), &[]);
    assert_eq!(output, include_str!("utilities/awk.expected"));
}

/// Archives that GNU tar made, in its own format and in that of pax, with names
/// of 120 octets. The first has links that lead out of the directory, and a file
/// `../evil`, which stays out.
#[test]
fn archives_of_others_are_read() {
    let script = "mkdir a b; cd a; tar -xf ../gnu.tar 2>&1; echo $?; ls -l d | cut -c 1-10,47-80\n\
                  cat d/n*; cd ../b; tar -xf ../pax.tar; echo $?; cat d/one d/n*; ls ..\n";
    let output = run(
        script,
        &[
            ("gnu.tar", include_bytes!("utilities/gnu.tar")),
            ("pax.tar", include_bytes!("utilities/pax.tar")),
        ],
    );
    let long = "n".repeat(120);
    assert_eq!(
        output,
        format!(
            "tar: ../evil leads out of the directory, and is left out\n1\n\
             lrwxrwxrwx abs -> /tmp\n-rw-r--r-- {}\n-rw-r--r-- one\n\
             lrwxrwxrwx out -> ../../up\nlong\n0\none\nlong\na\nb\ngnu.tar\npax.tar\n\
             script\nstatus 0\n",
            &long[..33]
        )
    );
}

macro_rules! scripts {
    ($($name:ident)*) => {
        $(
            #[test]
            fn $name() {
                check(stringify!($name));
            }
        )*

        /// Every script of the directory has a test.
        #[test]
        fn no_script_is_left_out() {
            let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/utilities");
            let mut found: Vec<String> = fs::read_dir(dir)
                .unwrap()
                .filter_map(|e| Some(e.unwrap().file_name().to_str()?.strip_suffix(".out")?.to_owned()))
                .collect();
            found.sort();
            assert_eq!(found, [$(stringify!($name)),*]);
        }
    };
}

scripts! {
    awk cut diff fifo files find grep make sed sort tar
}
