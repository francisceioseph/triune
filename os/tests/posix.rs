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
