//! Checks the POSIX calls of milestone M10 from C programs, each run as the
//! shell that `init` starts, with the environment `init` gives it.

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

/// Boots Triune OS with the C program `os/tests/posix/NAME.c` as the shell
/// that `init` starts; returns how the machine stopped and what the program
/// wrote.
fn run(name: &str) -> (Stop, String) {
    run_at(name, 0)
}

/// Runs as `run` does, with the real-time clock at `epoch` seconds since
/// 1970 at reset.
fn run_at(name: &str, epoch: i64) -> (Stop, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/posix")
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
    system.set_epoch(tisa::Word::new(epoch.into()).expect("a word"));
    let stop = system.run(Some(LIMIT)).expect("no host I/O error");
    let output = String::from_utf8_lossy(&system.into_output()).into_owned();
    // The kernel's two lines of boot messages give sizes that depend on
    // the build.
    let rest = output.splitn(3, '\n').nth(2).unwrap_or("").to_owned();
    (stop, rest)
}

/// `rename`, `link`, `access` and `ftruncate` (ADR-0042), the environment
/// and the limits of `execve` (ADR-0041).
#[test]
fn files_and_the_environment() {
    let (stop, output) = run("files");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "PATH=/bin HOME=/\n\
         X=1\n\
         X unset\n\
         setenv a=b: -1 Invalid argument\n\
         rename a b: 0 \n\
         access a: -1 No such file or directory\n\
         access b: 0 \n\
         rename c over b: 0 \n\
         b holds 6 octets\n\
         rename d into d/e: -1 Invalid argument\n\
         rename d to w/g: 0 \n\
         access g/e: 0 \n\
         chdir g/e/..: 0 \n\
         cwd /w/g\n\
         rename g/e to e: 0 \n\
         e/.. is /w: 1\n\
         rename b over dir e: -1 Is a directory\n\
         rename dir e over b: -1 Not a directory\n\
         rename g over non-empty full: -1 Directory not empty\n\
         rename e over empty g: 0 \n\
         rename missing: -1 No such file or directory\n\
         rename ..: -1 Invalid argument\n\
         link b l: 0 \n\
         links of b: 2\n\
         link again: -1 File exists\n\
         link dir: -1 Operation not permitted\n\
         rename b over its link: 0 \n\
         unlink l: 0 \n\
         links of b: 1\n\
         ftruncate 2: 0 \n\
         size 2\n\
         ftruncate 4: 0 \n\
         read 4: 103 97 0 0\n\
         truncate 0: 0 \n\
         size 0\n\
         ftruncate read-only: -1 Invalid argument\n\
         ftruncate -1: -1 Invalid argument\n\
         execve 17 arguments: -1 Argument list too long\n\
         execve 299 octets: -1 Argument list too long\n"
    );
}

/// The clocks, sleeping and calendar time, and the times of files
/// (ADR-0044).
#[test]
fn clocks_and_times() {
    let (stop, output) = run_at("time", 1_765_324_800);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "0: Thu Jan  1 00:00:00 UTC 1970|1970-01-01 00:00:00|001|0|01/01/70\n\
         -1: Wed Dec 31 23:59:59 UTC 1969|1969-12-31 23:59:59|365|-1|12/31/69\n\
         951782400: Tue Feb 29 00:00:00 UTC 2000|2000-02-29 00:00:00|060|951782400|02/29/00\n\
         1765324800: Wed Dec 10 00:00:00 UTC 2025|2025-12-10 00:00:00|344|1765324800|12/10/25\n\
         4102444799: Thu Dec 31 23:59:59 UTC 2099|2099-12-31 23:59:59|365|4102444799|12/31/99\n\
         timegm: 1\n\
         now is today: 1\n\
         nanoseconds in range: 1\n\
         bad clock: -1 Invalid argument\n\
         nanosleep: 0, slept a quarter: 1\n\
         sleep: 0\n\
         slept a second: 1\n\
         bad nanosleep: -1 Invalid argument\n\
         new file is from today: 1\n\
         utimensat: 0\n\
         mtime: 951782400\n\
         omitted: 951782400\n\
         touched today: 1\n\
         missing: -1 No such file or directory\n\
         console from 1970: 0\n"
    );
}

/// Handlers, masks, alarms, interrupted calls, `SIGPIPE`, process groups
/// and the console's foreground group (ADR-0045).
#[test]
fn signals_and_groups() {
    let (stop, output) = run("signals");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "handled: 10, count 1\n\
         blocked: count 1\n\
         unblocked: count 2\n\
         ignored: alive\n\
         SIGKILL cannot be caught: 1 Invalid argument\n\
         alarm: 14\n\
         read interrupted: -1 Interrupted system call, by 14\n\
         broken pipe: -1 Broken pipe, signal 13\n\
         terminated: signal 15\n\
         ignoring TERM: exit 3\n\
         group of me: 1\n\
         same group: 1\n\
         group a: signal 15\n\
         group b: signal 15\n\
         no such group: -1 No such process\n\
         setpgid of a stranger: -1 No such process\n\
         foreground: 0\n\
         set foreground: 0, now 1\n"
    );
}
