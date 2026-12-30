//! Checks the POSIX calls of milestone M10 from C programs, each run as the
//! shell that `init` starts, with the environment `init` gives it.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::rc::Rc;

use tisa::Word;
use tisa::real::{self, F54, Format};
use tos::mkfs::Fs;
use tvm::device::{Arrival, Disk, Input};
use tvm::machine::{Config, Stop};
use tvm::platform::System;
use tvm::screen::WIDTH_PIXELS;

/// No program here needs more instructions than this.
const LIMIT: u64 = 100_000_000;

/// RAM for the tests: 3¹⁴ trytes, 2187 pages.
const RAM: usize = 4_782_969;

/// Colors of the look of the kit (ADR-0064), by day.
mod look {
    const fn gray(v: i64) -> i64 {
        757 * v
    }
    pub const DESKTOP: i64 = gray(-5);
    pub const SURFACE: i64 = gray(10);
    pub const SUNKEN: i64 = gray(13);
    pub const TITLE_KEY: i64 = gray(-11);
    pub const TITLE_IDLE: i64 = gray(7);
    pub const IDLE: i64 = gray(8);
    pub const RAISED: i64 = gray(12);
    /// (−12, −4, 9)
    pub const ACCENT: i64 = -12 * 729 - 4 * 27 + 9;
    /// (7, 10, 13)
    pub const SELECTION: i64 = 7 * 729 + 10 * 27 + 13;
    /// The body of windows, and the desktop, by night.
    pub const NIGHT_SURFACE: i64 = gray(-7);
    pub const NIGHT_DESKTOP: i64 = gray(-11);
    pub const NIGHT_SUNKEN: i64 = gray(-10);
    /// (3, 7, 13)
    pub const NIGHT_ACCENT: i64 = 3 * 729 + 7 * 27 + 13;
    /// (13, 3, −5)
    pub const NIGHT_MINUS: i64 = 13 * 729 + 3 * 27 - 5;
}

/// Boots Triune OS with the C program `os/tests/posix/NAME.c` as the shell
/// that `init` starts; returns how the machine stopped and what the program
/// wrote.
fn run(name: &str) -> (Stop, String) {
    run_at(name, 0)
}

/// Runs as `run` does, with the real-time clock at `epoch` seconds since
/// 1970 at reset.
fn run_at(name: &str, epoch: i64) -> (Stop, String) {
    run_with(name, epoch, |system| system.run(Some(LIMIT)))
}

/// Runs as `run_at` does, with `drive` running the machine.
fn run_with(
    name: &str,
    epoch: i64,
    drive: impl FnOnce(&mut System<Typed, Vec<u8>>) -> std::io::Result<Stop>,
) -> (Stop, String) {
    run_typing(name, epoch, b"", |system, _| drive(system))
}

/// Console input that a test types, as on a terminal: when nothing is
/// left, nothing more arrives. The test keeps a handle to type more.
#[derive(Clone)]
struct Typed(Rc<RefCell<VecDeque<u8>>>);

impl Typed {
    fn type_in(&self, octets: &[u8]) {
        self.0.borrow_mut().extend(octets);
    }
}

impl Input for Typed {
    fn next(&mut self, _wait: bool) -> std::io::Result<Arrival> {
        Ok(self
            .0
            .borrow_mut()
            .pop_front()
            .map_or(Arrival::NotYet, Arrival::Octet))
    }
}

/// Runs as `run_with` does, with `typed` as the console's input.
fn run_typing(
    name: &str,
    epoch: i64,
    typed: &[u8],
    drive: impl FnOnce(&mut System<Typed, Vec<u8>>, &Typed) -> std::io::Result<Stop>,
) -> (Stop, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/posix")
        .join(format!("{name}.c"));
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    run_program(&program, epoch, typed, drive)
}

/// Runs as `run_typing` does, with `program` as the shell.
fn run_program(
    program: &tisa::exec::Executable,
    epoch: i64,
    typed: &[u8],
    drive: impl FnOnce(&mut System<Typed, Vec<u8>>, &Typed) -> std::io::Result<Stop>,
) -> (Stop, String) {
    run_on(disk_of(program).image().unwrap(), epoch, typed, drive)
}

/// A disk with the devices, and `program` as the shell.
fn disk_of(program: &tisa::exec::Executable) -> Fs {
    disk_with(program, 2000, 100)
}

/// The same with this many blocks and inodes.
fn disk_with(program: &tisa::exec::Executable, blocks: usize, inodes: usize) -> Fs {
    let init = tos::program("init").unwrap();
    let mut fs = Fs::new(blocks, inodes);
    fs.add_device("/dev/console", 1).unwrap();
    fs.add_device("/dev/screen", 2).unwrap();
    fs.add_device("/dev/pointer", 3).unwrap();
    fs.add_device("/dev/null", 4).unwrap();
    fs.add_device("/dev/processes", 8).unwrap();
    fs.add_device("/dev/network", 9).unwrap();
    fs.add_device("/dev/trace", 10).unwrap();
    fs.add_file("/bin/init", &init.to_octets()).unwrap();
    fs.add_file("/bin/sh", &program.to_octets()).unwrap();
    if !program.uses.is_empty() {
        tos::add_libraries(&mut fs).unwrap();
    }
    tos::add_terminals(&mut fs).unwrap();
    fs
}

/// Boots from `disk`, whose `init` starts the program under test, with the
/// real-time clock at `epoch` seconds since 1970, and `typed` waiting on the
/// console, with `drive` running the machine.
fn run_on(
    disk: Vec<u8>,
    epoch: i64,
    typed: &[u8],
    drive: impl FnOnce(&mut System<Typed, Vec<u8>>, &Typed) -> std::io::Result<Stop>,
) -> (Stop, String) {
    let (stop, output, _) = run_keeping(disk, epoch, typed, drive);
    (stop, output)
}

/// The ticks of a transfer of the disk: processes meet in these tests while
/// one waits (ADR-0087). The disk of the other tests takes none.
const LATENCY: u32 = 700;

thread_local! {
    static HARTS: Cell<usize> = const { Cell::new(0) };
    static MEMORY: Cell<usize> = const { Cell::new(RAM) };
}

/// The harts of the machine: what the test asks for with `HARTS`, or else
/// `TOS_HARTS`, which runs these tests on more than one, or 1.
fn harts() -> usize {
    match HARTS.get() {
        0 => std::env::var("TOS_HARTS").map_or(1, |n| n.parse().expect("a number of harts")),
        n => n,
    }
}

/// Runs as `run_on` does, and returns the disk as the machine left it too.
fn run_keeping(
    disk: Vec<u8>,
    epoch: i64,
    typed: &[u8],
    drive: impl FnOnce(&mut System<Typed, Vec<u8>>, &Typed) -> std::io::Result<Stop>,
) -> (Stop, String, Vec<u8>) {
    let input = Typed(Rc::default());
    input.type_in(typed);
    let disk = Kept(Rc::new(RefCell::new(Cursor::new(disk))));
    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let config = Config {
        ram_size: MEMORY.get(),
    };
    let mut system =
        System::boot(config, &firmware, Some(&kernel), input.clone(), Vec::new()).expect("boots");
    let mut device = Disk::new(Box::new(disk.clone())).expect("a disk");
    device.set_latency(LATENCY);
    system.attach_disk(device);
    system.set_harts(harts());
    system.set_epoch(tisa::Word::new(epoch.into()).expect("a word"));
    let stop = drive(&mut system, &input).expect("no host I/O error");
    let output = String::from_utf8_lossy(&system.into_output()).into_owned();
    // The kernel's two lines of boot messages give sizes that depend on
    // the build.
    let rest = output.splitn(3, '\n').nth(2).unwrap_or("").to_owned();
    let image = disk.0.borrow().get_ref().clone();
    (stop, rest, image)
}

/// A disk that outlives the machine.
#[derive(Clone, Debug)]
struct Kept(Rc<RefCell<Cursor<Vec<u8>>>>);

impl Read for Kept {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().read(buf)
    }
}

impl Write for Kept {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Seek for Kept {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.0.borrow_mut().seek(pos)
    }
}

/// `rename`, `link`, `access` and `ftruncate` (ADR-0042), the environment,
/// the limits of `execve` and `/dev/null` (ADR-0074).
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
         execve 911 empty arguments: -1 Argument list too long\n\
         execve 910 empty arguments: -1 No such file or directory\n\
         execve 8184 octets: -1 Argument list too long\n\
         execve 8183 octets: -1 No such file or directory\n\
         execve 4000 and 4175 octets: -1 Argument list too long\n\
         execve 4000 and 4174 octets: -1 No such file or directory\n\
         execve a bad pointer: -1 Bad address\n\
         started with 910 arguments, 910 empty, then 1\n\
         started with 4000 and 4174 octets, y z\n\
         null: write 3, read 0, lseek 0, abc\n\
         null: device 1, size 0\n\
         null: ftruncate: -1 Invalid argument\n\
         null: ioctl: -1 Inappropriate ioctl for device\n"
    );
}

/// More open files than the 48 inodes that the kernel once kept, which stopped
/// the machine; and the errors of paths, with `getcwd` after a rename
/// (ADR-0077).
#[test]
fn paths_and_many_files() {
    let (stop, output) = run("paths");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "4 children opened 13 files each\n\
                  a name of 255: 0 \n\
         a name of 256: -1 File name too long\n\
         a folder of 256: -1 File name too long\n\
         a path of 1023: -1 No such file or directory\n\
         a path of 1024: -1 File name too long\n\
         a file as a folder: -1 Not a directory\n\
         a file with a slash: -1 Not a directory\n\
         a missing folder: -1 No such file or directory\n\
         cwd: /d1/in\n\
         cwd after a rename: /d2/in\n\
         cwd in 6 octets: -1 Numerical result out of range\n\
         cwd removed: -1 No such file or directory\n\
         a file in a removed folder: -1 No such file or directory\n\
         cwd at the root: /\n"
    );
}

/// A disk that cannot read a block gives `EIO` to the program that asks for
/// it, and the machine goes on (ADR-0077). A tryte of the image outside
/// ±9841 makes the disk fail (spec §9.8).
#[test]
fn a_block_that_cannot_be_read() {
    use tos::mkfs::BLOCK;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/posix/badblock.c");
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut fs = Fs::new(1000, 100);
    fs.add_device("/dev/console", 1).unwrap();
    fs.add_file("/bin/init", &tos::program("init").unwrap().to_octets())
        .unwrap();
    fs.add_file("/bin/sh", &program.to_octets()).unwrap();
    // A file of two blocks, whose second cannot be read; and a folder.
    let mut file = vec![b'1'; BLOCK];
    file.extend([b'~'; BLOCK]);
    fs.add_file("/data", &file).unwrap();
    fs.add_file("/bad/inside", b"x").unwrap();
    let mut image = fs.image().unwrap();
    let mut spoil = |found: &dyn Fn(&[u8]) -> bool| {
        let block = image
            .chunks_exact_mut(2 * BLOCK)
            .find(|b| found(b))
            .expect("the block");
        block[..2].copy_from_slice(&10_000_i16.to_le_bytes());
    };
    spoil(&|b| b.iter().step_by(2).all(|&o| o == b'~'));
    let inside: Vec<u8> = b"inside".iter().flat_map(|&o| [o, 0]).collect();
    spoil(&|b| b.windows(inside.len()).any(|w| w == inside));
    let (stop, output) = run_on(image, 0, b"", |system, _| system.run(Some(LIMIT)));
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "read 3000: 2187 \n\
         read on: -1 Input/output error\n\
         open in a bad folder: -1 Input/output error\n\
         make in a bad folder: -1 Input/output error\n\
         remove a bad folder: -1 Input/output error\n\
         a new file: 2 \n"
    );
}

/// Two files open to append, a write to a pipe that a signal stops, files
/// with holes, and `calloc` of a size that does not fit (ADR-0078).
#[test]
fn writes_lose_nothing() {
    let (stop, output) = run("writes");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "two that append: 11111222\n\
         after lseek to 0: 11111222333, at 11\n\
         appended and read: 0 then 11 octets\n\
         a write of 5000 interrupted: 2100\n\
         the reader got 2100\n\
         a write that a bad octet stops: 3\n\
         three files of 1500001 octets on a disk of 1000 blocks: 3\n\
         the hole: 0 0 0, then x\n\
         shorter, then written past the end: abc 0 0 0 z\n\
         shorter, then longer: abc 0 0 0, size 10\n\
         at the largest size: 5 of 9, then -1 File too large\n\
         write 0 past the end: 0, size 2\n\
         calloc: refused, Cannot allocate memory\n"
    );
}

/// Owners, groups and modes (ADR-0086): what a user may do with the files of
/// root and with its own.
#[test]
fn owners_and_modes() {
    let (stop, output) = run("owners");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "/tmp: 41777 0:0\n\
         /set: 42777 0:50\n\
         root reads mode 0: ok\n\
         root runs mode 0644: Permission denied\n\
         read 0644: ok\n\
         write 0644: Permission denied\n\
         read 0600: Permission denied\n\
         empty 0600: Permission denied\n\
         0604 as the group: Permission denied\n\
         create in /: Permission denied\n\
         open what is there, with O_CREAT: ok\n\
         remove from /: Permission denied\n\
         rename in /: Permission denied\n\
         link in /: Permission denied\n\
         symlink in /: Permission denied\n\
         mkdir in /: Permission denied\n\
         chmod: Operation not permitted\n\
         chown: Operation not permitted\n\
         times: Permission denied\n\
         through 0700: Permission denied\n\
         chdir 0700: Permission denied\n\
         list 0711: Permission denied\n\
         through 0711: ok\n\
         chdir 0711: ok\n\
         access read: ok\n\
         access write: Permission denied\n\
         run without x: Permission denied\n\
         mine: ok\n\
         /tmp/mine: 100644 1000:1000\n\
         remove another's in /tmp: Operation not permitted\n\
         rename another's in /tmp: Operation not permitted\n\
         replace another's in /tmp: Operation not permitted\n\
         rename mine in /tmp: ok\n\
         give mine away: Operation not permitted\n\
         give mine to my group: ok\n\
         give mine to another group: Operation not permitted\n\
         chmod mine: ok\n\
         read mine of mode 0: Permission denied\n\
         a mode without write, for a new file: ok\n\
         /tmp/ro: 100444 1000:1000\n\
         /tmp/private: 100600 1000:1000\n\
         /tmp/dir: 40700 1000:1000\n\
         /tmp/link: 120777 1000:1000\n\
         /set/f: 100600 1000:50\n\
         /set/d: 42700 1000:50\n\
         setuid 0: Operation not permitted\n\
         setgid 0: Operation not permitted\n\
         setuid 1000: ok\n\
         seteuid 7: Operation not permitted\n\
         setreuid -1 -1: ok\n\
         kill 1: Operation not permitted\n\
         kill the parent: Operation not permitted\n\
         kill -1: ok\n\
         kill myself: ok\n\
         copy: ok\n\
         /suid: 106755 0:0\n\
         real 1000:1000, effective 0:0\n\
           opens the file of its owner: ok\n\
           access asks for the real user: Permission denied\n\
           drops to the real user: ok\n\
           no longer opens it: Permission denied\n\
           comes back: ok\n\
           gives it up: ok\n\
           real 1000, effective 1000\n\
           and is still root behind: Operation not permitted\n\
         /suid: 100755 7:8\n\
         real 1000:1000, effective 7:1000\n\
           opens the file of its owner: Permission denied\n\
           access asks for the real user: Permission denied\n\
           drops to the real user: ok\n\
           no longer opens it: Permission denied\n\
           comes back: Operation not permitted\n\
           gives it up: ok\n\
           real 1000, effective 1000\n\
           and is still root behind: Operation not permitted\n\
         /mysuid: 100755 1000:1000\n\
         /mysuid: 100755 1000:1000\n"
    );
}

/// Groups beside the own one, and a console that changes hands (ADR-0125).
#[test]
fn groups_and_hangup() {
    let (stop, output) = run("groups");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output, include_str!("posix/groups.out"));
}

/// Whoever runs `passwd` cannot make it lose the passwords of others.
#[test]
fn a_crowded_passwd_loses_nothing() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/posix/crowded.c");
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut fs = disk_with(&program, 2500, 100);
    tos::add_libraries(&mut fs).unwrap();
    let passwd = tos::program("passwd").unwrap();
    fs.add_file("/bin/passwd", &passwd.to_octets()).unwrap();
    let users = b"root:x:0:0::/:/bin/sh\nme:x:1000:1000::/:/bin/sh\n";
    fs.add_file("/etc/passwd", users).unwrap();
    fs.add_file("/etc/shadow", b"root:!:::::::\nme:!:::::::\nana:!:::::::\n")
        .unwrap();
    let (stop, output) = run_on(fs.image().unwrap(), 0, b"", |system, input| {
        // What is typed before it is asked for is lost.
        for _ in 0..60 {
            let stop = system.run(Some(system.steps() + 2_000_000))?;
            if stop != Stop::StepLimit {
                return Ok(stop);
            }
            input.type_in(b"one\n");
        }
        Ok(Stop::StepLimit)
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output, include_str!("posix/crowded.out"));
}

/// Symbolic links, names of 255 octets, files past the indirect block, and the
/// times of access and of change (ADR-0085).
#[test]
fn links_names_and_times() {
    let (stop, output) = run_at("links", 1_765_324_800);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "symlink: ok, again: File exists\n\
         through it: data; O_NOFOLLOW: Too many levels of symbolic links\n\
         stat 100644 4, lstat 120777 1\n\
         readlink: 1 f, of a file: Invalid argument\n\
         in directories: data data Is a directory\n\
         as a directory: Too many levels of symbolic links, Not a directory\n\
         working directory: /d\n\
         dangling: No such file or directory, access: No such file or directory\n\
         O_EXCL: File exists\n\
         O_NOFOLLOW: Too many levels of symbolic links\n\
         mkdir: File exists\n\
         made: through\n\
         loop: Too many levels of symbolic links, inside: Too many levels of symbolic links\n\
         8 links: through, 9: Too many levels of symbolic links\n\
         empty: No such file or directory\n\
         1023 octets: ok, 1023, through it: File name too long\n\
         a hard link to a link: 120777, links 2\n\
         moved: ok, the file stays: data\n\
         rmdir of a link: Not a directory, unlink with a slash: Is a directory\n\
         the directory stays: data\n\
         names: 255, 256 octets: File name too long\n\
         seen 255, of 32640 octets\n\
         made again: 128, the directory did not grow by more than a block\n\
         removed 255, rmdir: ok, links: 1\n\
         far: 1\n\
         edge 0 end 3 edg\n\
         after a hole: 3 0\n\
         set: a1000 m2000 c0\n\
         later: a1005 m2005 c5\n\
         read: a0 m2005 c5\n\
         read again: a5 m2010 c10\n\
         linked: a5 m2010 c0\n\
         written: a10 m0 c0\n\
         one omitted: a10 m2015 c0\n\
         the link: a1015 m2015 c0\n\
         not the file: a10 m2015 c0\n"
    );
}

/// `execve` maps the shared libraries that a program names, and refuses it if
/// one is not there or is another version (ADR-0083).
#[test]
fn programs_use_the_libraries_they_were_linked_with() {
    use tisa::exec::Uses;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/posix/linked.c");
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut fs = disk_of(&program);
    tos::add_libraries(&mut fs).unwrap();
    let good = tos::program("echo").unwrap();
    let mut add = |name: &str, change: &dyn Fn(&mut tisa::exec::Executable)| {
        let mut exec = good.clone();
        change(&mut exec);
        fs.add_file(&format!("/bin/{name}"), &exec.to_octets())
            .unwrap();
    };
    let one = tisa::Word::new(1).unwrap();
    add("good", &|_| {});
    add("stale", &|e| e.uses[0].stamp = one);
    add("alone", &|e| {
        e.uses.push(Uses {
            name: "libnone".into(),
            stamp: one,
        });
    });
    // A program is no library.
    fs.add_file("/lib/libwrong", &program.to_octets()).unwrap();
    let mut wrong = good.clone();
    wrong.uses.push(Uses {
        name: "libwrong".into(),
        stamp: one,
    });
    fs.add_file("/bin/program", &wrong.to_octets()).unwrap();
    fs.mkdir("/lib/libdir").unwrap();
    let mut folder = good.clone();
    folder.uses.push(Uses {
        name: "libdir".into(),
        stamp: one,
    });
    fs.add_file("/bin/folder", &folder.to_octets()).unwrap();
    let mut twice = good.clone();
    twice.uses.push(twice.uses[0].clone());
    fs.add_file("/bin/twice", &twice.to_octets()).unwrap();
    // Version 1: octets 6 … 11 hold the second word.
    let mut old = good.to_octets();
    old[6] = 1;
    fs.add_file("/bin/old", &old).unwrap();
    fs.add_file("/bin/cat", &tos::program("cat").unwrap().to_octets())
        .unwrap();
    let (stop, output) = run_on(fs.image().unwrap(), 0, b"", |system, _| {
        system.run(Some(LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let kernel = |what: &str| format!("[kernel] {what}\n");
    let (told, fault) = output.split_once("[kernel] pid ").expect("a fault");
    assert!(fault.contains("instruction-page-fault"), "{fault}");
    assert!(
        fault.ends_with("\nconstants executed: signal 11\n"),
        "{fault}"
    );
    assert_eq!(
        told,
        [
            "hello\nhello\nstatus 0, spawned: ok\n".to_owned(),
            kernel("/bin/stale was made for another /lib/libc"),
            "/bin/stale: Exec format error\n".to_owned(),
            kernel("/bin/stale was made for another /lib/libc"),
            "status 1, spawned: Exec format error\n".to_owned(),
            kernel("/bin/alone needs /lib/libnone, which is not there"),
            "/bin/alone: Exec format error\n".to_owned(),
            kernel("/bin/alone needs /lib/libnone, which is not there"),
            "status 1, spawned: Exec format error\n".to_owned(),
            kernel("/bin/program was made for another /lib/libwrong"),
            "/bin/program: Exec format error\n".to_owned(),
            kernel("/bin/program was made for another /lib/libwrong"),
            "status 1, spawned: Exec format error\n".to_owned(),
            kernel("/bin/folder was made for another /lib/libdir"),
            "/bin/folder: Exec format error\n".to_owned(),
            kernel("/bin/folder was made for another /lib/libdir"),
            "status 1, spawned: Exec format error\n\
             /bin/twice: Exec format error\n\
             status 1, spawned: Exec format error\n\
             /lib/libc: Exec format error\n\
             status 1, spawned: Exec format error\n\
             /bin/old: Exec format error\n\
             status 1, spawned: Exec format error\n\
             ready\n\
             in use: Text file busy\n\
             after: opened\n"
                .to_owned(),
        ]
        .concat()
    );
}

/// What programs wrote, without what the kernel says when it ends one, which
/// may come in the middle of a line; and how often it did.
fn without_kernel(output: &str) -> (String, usize) {
    let mut parts = output.split("[kernel] ");
    let mut told = parts.next().unwrap_or("").to_owned();
    let mut said = 0;
    for part in parts {
        said += 1;
        told += part.split_once('\n').map_or("", |(_, rest)| rest);
    }
    (told, said)
}

/// The faults of a program are signals, which it may catch, and `abort` sends
/// one (ADR-0079).
#[test]
fn faults_are_signals() {
    let (stop, output) = run("faults");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let (told, said) = without_kernel(&output);
    assert_eq!(said, 6, "{output}");
    let told: Vec<&str> = told.lines().collect();
    assert_eq!(
        told,
        [
            "null: caught 11, exit 11",
            "null, not caught: signal 11",
            "null, ignored: signal 11",
            "null, blocked: signal 11",
            "null in the handler: signal 11",
            "stack overflow, caught: signal 11",
            "stack overflow, on another stack: caught 11, exit 11",
            "stack overflow, twice: caught 11 on stack 1, caught 11 on stack 1, exit 2",
            "a large stack: exit 5",
            "under the stack: signal 11",
            "divide by zero: caught 8, exit 8",
            "divide by zero, not caught: signal 8",
            "misaligned: caught 7, exit 7",
            "breakpoint: caught 5, exit 5",
            "illegal instruction: caught 4, exit 4",
            "a handler that returns once: exit 1",
            "abort: signal 6",
            "abort, ignored: signal 6",
            "abort, blocked: signal 6",
            "abort, caught: caught 6, signal 6",
        ],
        "{output}"
    );
}

/// Memory is given when it is touched and copied when it is written, and what
/// is refused is refused at once (ADR-0080).
#[test]
fn memory_is_given_when_touched() {
    use tos::mkfs::BLOCK;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/posix/memory.c");
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut fs = disk_of(&program);
    for name in ["true", "false"] {
        fs.add_file(
            &format!("/bin/{name}"),
            &tos::program(name).unwrap().to_octets(),
        )
        .unwrap();
    }
    tos::add_libraries(&mut fs).unwrap();
    let bad = tos::program("ls").unwrap().to_octets();
    fs.add_file("/bin/bad", &bad).unwrap();
    let mut image = fs.image().unwrap();
    // Its second block, which its first page needs, cannot be read.
    let second: Vec<u8> = bad[BLOCK..2 * BLOCK].iter().flat_map(|&o| [o, 0]).collect();
    let block = image
        .chunks_exact_mut(2 * BLOCK)
        .find(|b| *b == second.as_slice())
        .expect("the block");
    block[..2].copy_from_slice(&10_000_i16.to_le_bytes());
    let (stop, output) = run_on(image, 0, b"", |system, _| system.run(Some(4 * LIMIT)));
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let (told, _) = without_kernel(&output);
    let told: Vec<&str> = told.lines().collect();
    assert_eq!(
        told,
        [
            "200 pages of heap: 0 faults, then 200",
            "child: sum 19900, 3 pages copied, 100 100 100",
            "parent: 0 7 199",
            "child, after the parent wrote: 1 as it was",
            "parent: 55 changed",
            "read to new pages: 6561, 0 a a 0",
            "child: aaaaabb",
            "parent: aaa",
            "read to the text: -1 Bad address",
            "brk: over 1000 pages, Cannot allocate memory",
            "fork: -1 Cannot allocate memory",
            "pipe: -1 Cannot allocate memory",
            "every page is there: 1",
            "a program: 0, and another in its file: 1",
            "a program open to be written: Text file busy",
            "a program that runs, opened to be written: -1 Text file busy",
            "to be read: yes",
            "a page that cannot be read: signal 7",
            "pages lost: 0, promises lost: 0",
        ],
        "{output}"
    );
}

/// Files and memory that processes share, protection of pages, and programs
/// started without a copy of the process (ADR-0082).
#[test]
fn memory_is_mapped() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/posix/mmap.c");
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut fs = disk_of(&program);
    tos::add_libraries(&mut fs).unwrap();
    fs.add_file("/bin/echo", &tos::program("echo").unwrap().to_octets())
        .unwrap();
    let (stop, output, disk) = run_keeping(fs.image().unwrap(), 0, b"", |system, _| {
        system.run(Some(LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let (told, _) = without_kernel(&output);
    let told: Vec<&str> = told.lines().collect();
    assert_eq!(
        told,
        [
            "shared b c, own a",
            "after unmapping the first page: c, the first: signal 11",
            "read sees the mapping: mxx",
            "the mapping sees write: 1 2",
            "private: 2 p, shared: x",
            "past the end, in its page: 0",
            "a page that the file lost: signal 7",
            "and has again: 0",
            "msync of no octet: Invalid argument, of octets: ok",
            "on the disk: myzx, to write a file open to read: Permission denied",
            "in the hole: 0 h",
            "read only: 0, written: signal 11",
            "executed: signal 11, with PROT_EXEC: signal 4",
            "no access: signal 11, by read: Bad address, again: 7",
            "write and execute: Operation not supported",
            "over a gap: Cannot allocate memory, filled: 1, ok",
            "too much: Cannot allocate memory, more than there is: Cannot allocate memory, \
             which keeps 0 pages, \
             munmap of half a page: Invalid argument",
            "hello there",
            "spawned: 0, ended 0",
            "to a file: 0, ended 0, hello there",
            "no such program: No such file or directory, errno 0, pid 5, \
             children: No child processes",
            "no such file: No such file or directory",
            "sh /script arg",
            "a script: 0, ended 3",
            "fork: Cannot allocate memory",
            "hello there",
            "spawned: 0, ended 0",
            "handler 2",
        ],
        "{output}"
    );
    assert_eq!(tos::mkfs::check(&disk), [""; 0]);
}

/// A write that fails leaves no block past the end of its file, which the
/// calls of `fuzz` found.
#[test]
fn a_write_that_fails_leaves_no_block() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/posix/failed.c");
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = disk_of(&program).image().unwrap();
    let (stop, output, disk) = run_keeping(disk, 0, b"", |system, _| system.run(Some(LIMIT)));
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "/first: -1 Invalid argument\n\
         /later: -1 Invalid argument\n\
         /indirect: -1 Invalid argument\n\
         /address: -1 Bad address\n"
    );
    assert_eq!(tos::mkfs::check(&disk), [""; 0]);
}

/// Makes `calls` calls to the kernel that mean little, then checks
/// that the system goes on and that the disk is whole.
fn fuzz(calls: u64, seed: u64) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/posix/fuzz.c");
    let text = std::fs::read_to_string(source).unwrap();
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("fuzz{seed}-{calls}.c"));
    std::fs::write(
        &path,
        format!("#define CALLS {calls}\n#define SEED {seed}\n{text}"),
    )
    .unwrap();
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut fs = disk_of(&program);
    fs.add_file("/bin/true", &tos::program("true").unwrap().to_octets())
        .unwrap();
    let limit = 2_000_000_000 + calls * 200_000;
    let (stop, output, disk) = run_keeping(fs.image().unwrap(), 0, b"", |system, _| {
        system.run(Some(limit))
    });
    let end: Vec<&str> = output
        .lines()
        .rev()
        .filter(|l| l.contains("pages"))
        .take(40)
        .collect();
    assert_eq!(stop, Stop::Exit(0), "seed {seed}: {end:#?}");
    assert!(
        output.ends_with(" stuck, lost 0 pages and 0 promises: still here\n"),
        "seed {seed}: {end:#?}"
    );
    let mut wrong = tos::mkfs::check(&disk);
    // A call may find a path in the memory and take its name away: that of the
    // console, or of /bin/init. Init has the one open and runs the other, to the end.
    let held = ["/dev/console", "/bin/init"].map(|path| {
        let inode = fs.number_of(path).unwrap();
        format!("inode {inode} {}", tos::mkfs::NO_NAME)
    });
    wrong.retain(|w| !held.contains(w));
    assert!(wrong.is_empty(), "seed {seed}: {wrong:#?}");
}

#[test]
fn calls_that_mean_little() {
    // Machines apart, at the same time.
    std::thread::scope(|scope| {
        for seed in 1..=4 {
            scope.spawn(move || fuzz(25_000, seed));
        }
    });
}

/// Ten times as many: `cargo test --release -p tos -- --ignored a_million`.
#[test]
#[ignore = "takes minutes"]
fn a_million_calls_that_mean_little() {
    for seed in 2..12 {
        fuzz(100_000, 1000 * seed);
    }
}

/// The system disk leaves room for the user's files: a picture of Paint takes
/// 248 blocks. Lua took some 150 of the 3100 that were free before it, and
/// what the C library got for os-test 40 (ADR-0126).
#[test]
fn the_system_disk_has_room() {
    use tos::mkfs::BLOCK;
    let image = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let empty = image
        .chunks_exact(2 * BLOCK)
        .filter(|b| b.iter().all(|&o| o == 0))
        .count();
    assert!(empty >= 2800, "{empty} free blocks");
}

/// The programs and the shared libraries stay small (ADR-0083). When each program
/// had its own copy of the libraries, 47 programs took 4 567 930 octets, and with
/// them less than half. There are more by now, among them awk and the window
/// server, and the libraries have floating point, UTF-8 and more letters. The awk
/// in `TObjC` takes 164 150 octets more than the one in C did (ADR-0097), and the
/// kit has grown with bundles, documents and services (ADR-0106 to ADR-0108),
/// and with the windows that are texts, which took it past 3 100 000 (ADR-0111).
/// The programs of the network and the pages of HTML took it past 3 300 000
/// (ADR-0118), and TISA Explorer, Logic Lab and the table of the instructions past
/// 3 500 000 (ADR-0122). The assembler and the linker took it past 3 700 000 (ADR-0123),
/// and the C compiler past 4 200 000 (ADR-0124). Lua, which is not ours, is 440 000 more,
/// and the C library of POSIX.1-2024 took it past 4 900 000 (ADR-0126).
#[test]
fn the_libraries_make_the_programs_small() {
    let of = |e: &tisa::exec::Executable| e.to_octets().len();
    let libraries = tos::libraries().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut total: usize = libraries.iter().map(|l| of(&l.library.file)).sum();
    for name in tos::program_names().unwrap() {
        let exec = tos::program(&name).unwrap_or_else(|e| panic!("{name}: {}", e.join("\n")));
        let alone = matches!(name.as_str(), "init" | "true" | "false");
        assert_eq!(exec.uses.is_empty(), alone, "{name}");
        total += of(&exec);
    }
    assert!(total < 5_000_000, "{total} octets");
}

/// While a process waits for the disk, others run (ADR-0087): one that only
/// counts goes on, two that read get their octets, and one that calls the
/// kernel gets its turns.
#[test]
fn others_run_while_the_disk_works() {
    let (stop, output) = run("slow");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "alone: right\n\
         beside a program that counts: right\n\
         it counted meanwhile: yes\n\
         the reader is not held up: yes\n\
         two readers at once: right\n\
         a third makes calls: yes\n\
         ended while they read: 20 of 20, and the file is right\n"
    );
}

/// On a full disk `mkdir` gives `ENOSPC`, and no inode, block or link is
/// lost; a directory that goes gives back its own, also one of the image. A
/// directory counts its entry, its `.` and the `..` of each in it (ADR-0029).
#[test]
fn a_full_disk_refuses_a_directory() {
    // Filling the disk takes longer than most programs run.
    let (stop, output) = run_with("full", 0, |system| system.run(Some(3 * LIMIT)));
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "links of /: 5\n\
         no block: write: -1 No space left on device\n\
         no block: mkdir failed 120 times\n\
         access d: -1 No such file or directory\n\
         links of /: 5\n\
         one block: mkdir in p failed 120 times\n\
         access p/d: -1 No such file or directory\n\
         links of p: 2\n\
         one block: mkdir: 0 \n\
         access d/..: 0 \n\
         links of /: 6\n\
         mkdir d/e: -1 No space left on device\n\
         rmdir d: 0 \n\
         links of /: 5\n\
         the last block: write: 1 \n\
         rmdir dev: 0 \n\
         write: 1 \n\
         links of a: 2\n\
         no block: write: -1 No space left on device\n\
         rename a over b: 0 \n\
         write: 1 \n\
         links of /: 5, of b: 2\n"
    );
}

/// Numbers and fields read from strings, options, and `setjmp` (ADR-0073), as
/// the C library of Linux gives them.
#[test]
fn strings_are_scanned_as_on_linux() {
    let (stop, output) = run("scan");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output, include_str!("posix/scan.out"));
}

/// The precision of `printf`, `getline`, `strstr` and `atexit` (ADR-0073), as
/// the C library of Linux has them.
#[test]
fn lines_are_read_and_printed_as_on_linux() {
    let (stop, output) = run("lines");
    assert_eq!(stop, Stop::Exit(3), "{output}");
    assert_eq!(output, include_str!("posix/lines.out"));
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

/// The registers of real numbers belong to a process (ADR-0103).
#[test]
fn registers_of_real_numbers() {
    let (stop, output) = run("reals");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "a handler uses them first: 0\n\
         a bad instruction: 4\n\
         at first: 0 wrong\n\
         turns: 0 0 0 0 0 0\n\
         a signal: 0\n\
         interrupted: 0, by more than one: 1\n\
         fork: 0, 0\n\
         longjmp: 0\n\
         execve: 0\n"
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
         foreground: 1\n\
         set foreground: 0, now 1\n"
    );
}

/// Regular expressions, `fnmatch` and the rest of `<string.h>` (ADR-0092),
/// compared with what a host's C library gives.
#[test]
fn regular_expressions_and_strings() {
    let (stop, output) = run_with("regex", 0, |system| system.run(Some(3 * LIMIT)));
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output.replace("\r\n", "\n"),
        include_str!("posix/regex.out")
    );
}

/// UTF-8 and wide characters in the C library (ADR-0096), compared with what a
/// host's gives.
#[test]
fn text() {
    let (stop, output) = run("text");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output.replace("\r\n", "\n"), include_str!("posix/text.out"));
}

/// Floating point in the C library (ADR-0095), compared with what a host's
/// gives.
#[test]
fn floating_point() {
    let (stop, output) = run_with("real", 0, |system| system.run(Some(3 * LIMIT)));
    assert_eq!(stop, Stop::Exit(0), "{output}");
    for (line, want) in output
        .replace("\r\n", "\n")
        .lines()
        .zip(include_str!("posix/real.out").lines())
    {
        assert_eq!(line, want);
    }
    assert_eq!(output.replace("\r\n", "\n"), include_str!("posix/real.out"));
}

/// A number as `tmath.c` writes its two words.
fn ternary_real(high: &str, low: &str) -> F54 {
    let word = |w: &str| Word::new(w.parse().unwrap()).unwrap();
    F54::from_words(word(high), word(low))
}

/// What `tisa::real` reads in `text`.
fn read_real(text: &str, format: Format) -> F54 {
    let x = match text.strip_prefix('-') {
        Some(rest) => -real::parse(rest, format).unwrap(),
        // A sign is in the trits.
        None => real::parse(text, format).unwrap(),
    };
    x.cut(format)
}

/// Whether `text` gives `x` back, and no decimal number with one digit fewer does.
fn is_shortest(text: &str, x: F54, format: Format) -> bool {
    let (digits, exponent) = text.split_once('e').unwrap_or((text, "0"));
    let fraction = digits.split_once('.').map_or(0, |(_, f)| f.len() as i32);
    let whole: i128 = digits.replace(['-', '.'], "").parse().unwrap();
    let (mut whole, mut place) = (whole, exponent.parse::<i32>().unwrap() - fraction);
    while whole % 10 == 0 {
        whole /= 10;
        place += 1;
    }
    let sign = if text.starts_with('-') { "-" } else { "" };
    let shorter = [whole / 10, whole / 10 + 1];
    read_real(text, format) == x
        && (whole < 10
            || shorter
                .iter()
                .all(|w| read_real(&format!("{sign}{w}e{}", place + 1), format) != x))
}

/// `<tmath.h>` (ADR-0104), against `tisa::real`, which computes in another way.
#[test]
fn text_of_ternary_reals() {
    let (stop, output) = run_with("tmath", 0, |system| system.run(Some(3 * LIMIT)));
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let output = output.replace("\r\n", "\n");
    let (mut read, mut written, mut rest) = (0, 0, String::new());
    for line in output.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        if f[0] == "read" {
            let digits = "3".repeat(2998);
            let (text, length) = match f[1] {
                "thirds" => (format!("0.{digits}"), 3000),
                "above" => (
                    format!("4431469059826250547964.5{}1", "0".repeat(2286)),
                    2311,
                ),
                "zeros" => ("7e-3".to_owned(), 3004),
                text => (text.to_owned(), text.len()),
            };
            let x = read_real(&text, Format::F54);
            assert_eq!(ternary_real(f[2], f[3]), x, "{line}");
            assert_eq!(
                ternary_real(f[4], f[5]),
                read_real(&text, Format::F27),
                "{line}"
            );
            assert_eq!(f[6], length.to_string(), "{line}");
            let out = x == F54::INFINITY || x == F54::ZERO && !["0", "0t0"].contains(&f[1]);
            assert_eq!(f[7], if out { "34" } else { "0" }, "{line}");
            read += 1;
        } else if f[0] == "write" {
            let (x, single) = (ternary_real(f[1], f[2]), ternary_real(f[6], f[7]));
            assert!(is_shortest(f[3], x, Format::F54), "{line}");
            assert_eq!(read_real(f[4], Format::F54), x, "{line}");
            assert_eq!(read_real(f[5], Format::F54), x, "{line}");
            assert_eq!(single, x.cut(Format::F27), "{line}");
            if single.is_nan() || single == F54::INFINITY || single == -F54::INFINITY {
                assert!(f[8].ends_with("inf"), "{line}");
            } else if single == F54::ZERO {
                assert_eq!(f[8], "0", "{line}");
            } else {
                assert!(is_shortest(f[8], single, Format::F27), "{line}");
            }
            written += 1;
        } else {
            rest.push_str(line);
            rest.push('\n');
        }
    }
    assert_eq!((read, written), (58, 67));
    assert_eq!(
        rest,
        "' +7x' 7 'x'\n\
         '-0t1T' -2 ''\n\
         '0tx' 0 'tx'\n\
         '1e' 1 'e'\n\
         '1e+' 1 'e+'\n\
         '0t1p' 1 'p'\n\
         'inf' inf ''\n\
         '-Infinity' -inf ''\n\
         'NaN' nan ''\n\
         '' 0 ''\n\
         '.' 0 '.'\n\
         'x' 0 'x'\n\
         '1.2.3' 1.2 '.3'\n\
         0.7 0.6666667 0.6666666666667 0.6666666666666666667 0.6666666666666666666666667 \
         1e+05 0.001 0tT.1 0t0 -inf 0.333 24 3\n\
         1.4142135623730950488018 1 1\n\
         1 1\n"
    );
}

/// `/dev/processes`, and the time that processes run (ADR-0092).
#[test]
fn processes_and_their_time() {
    let (stop, output) = run("processes");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output, include_str!("posix/processes.out"));
}

/// `/dev/trace`, and what a process did so far (ADR-0121), on one hart and on three.
#[test]
fn a_process_watches_another() {
    for harts in [1, 3] {
        HARTS.set(harts);
        let (stop, output) = run("trace");
        assert_eq!(stop, Stop::Exit(0), "{output}");
        assert_eq!(output, include_str!("posix/trace.out"), "{harts}");
    }
}

/// Processes on three harts at once, and who is nice (ADR-0113).
#[test]
fn processes_on_harts() {
    HARTS.set(3);
    let (stop, output) = run("harts");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output, include_str!("posix/harts.out"));
}

/// Threads on three harts, and on one (ADR-0114).
#[test]
fn threads_on_harts() {
    for harts in [3, 1] {
        HARTS.set(harts);
        let (stop, output) = run("threads");
        assert_eq!(stop, Stop::Exit(0), "{output}");
        // The kernel says where the stack that grows too far ends.
        let ours = |l: &&str| !l.starts_with("[kernel]");
        let output: String = output.split_inclusive('\n').filter(ours).collect();
        assert_eq!(output, include_str!("posix/threads.out"), "{harts}");
    }
}

/// The same machine with one hart: the nice get less of it, but some.
#[test]
fn nice_processes_get_less() {
    HARTS.set(1);
    let (stop, output) = run("nice");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output, include_str!("posix/nice.out"));
}

/// The sockets of the network inside one machine (ADR-0117).
#[test]
fn network() {
    let (stop, output) = run("network");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output, include_str!("posix/network.out"));
}

/// Local sockets (ADR-0098): pairs, names, who connects, descriptors on their way.
#[test]
fn sockets() {
    let (stop, output) = run("sockets");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output, include_str!("posix/sockets.out"));
}

/// Calls of POSIX.1-2024 (ADR-0126): locks, fifos, places, waitid, clocks. The disk is
/// good after them, the fifo in it included.
#[test]
fn the_edition_of_2024() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/posix/edition.c");
    let program = tos::c_program(&[path]).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let image = disk_of(&program).image().unwrap();
    let (stop, output, disk) = run_keeping(image, 1_798_632_000, b"", |system, _| {
        system.run(Some(LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output.lines().count(), 31, "{output}");
    for line in output.lines() {
        assert!(line.ends_with(": 1"), "{output}");
    }
    assert_eq!(tos::mkfs::check(&disk), [""; 0]);
}

/// The window server (ADR-0099) with programs that send what makes no sense, that
/// do not read, that are too many or that die: only they go.
#[test]
fn clients_that_make_no_sense() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/posix/clients.c");
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut fs = disk_of(&program);
    let windows = tos::program("windows").unwrap();
    fs.mkdir("/tmp").unwrap();
    fs.add_file("/bin/windows", &windows.to_octets()).unwrap();
    if program.uses.is_empty() {
        tos::add_libraries(&mut fs).unwrap();
    }
    // The middle of the two windows, each time that it changes.
    let mut seen = Vec::new();
    let (stop, output, disk) = run_keeping(fs.image().unwrap(), 0, b"", |system, _| {
        loop {
            let stop = system.run(Some(system.steps() + 1_000_000))?;
            let color = i64::from(system.picture().pixels[125 * 1024 + 125].value());
            if seen.last() != Some(&color) {
                seen.push(color);
            }
            if stop != Stop::StepLimit || system.steps() > 5 * LIMIT {
                return Ok(stop);
            }
        }
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let result = tos::mkfs::read(&disk, "/result").expect("a result");
    assert_eq!(
        String::from_utf8_lossy(&result),
        include_str!("posix/clients.out")
    );
    assert!(
        seen.ends_with(&[look::DESKTOP, 4000, -4000, 4000])
            || seen.ends_with(&[look::DESKTOP, 4000, -4000, 4000, 0]),
        "{seen:?}"
    );
}

/// Descriptors (ADR-0090): `fcntl`, calls relative to a directory, calls that
/// do not wait, `poll`, `select` and `sysconf`.
#[test]
fn descriptors_and_directories() {
    let (stop, output) = run("at");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let expected = [
        "F_DUPFD from 9: 9",
        "and the next: 10",
        "F_GETFD of them: 1",
        "changed: 10",
        "F_GETFL: 2",
        "of the same file, set through another: 1026",
        "its length after two writes: 6",
        "F_DUPFD from 81: -1 Invalid argument",
        "the last: 80",
        "one more: -1 Too many open files",
        "another command: -1 Invalid argument",
        "a closed one: -1 Bad file descriptor",
        "mkdirat: 0",
        "futimens: 0",
        "fstatat: 0",
        "size 5, times 100 200",
        "linkat: 0",
        "symlinkat: 0",
        "readlinkat: 5",
        "sub/x",
        "fchmodat: 0",
        "faccessat: 0",
        "not of a link: -1 Operation not supported",
        "fstatat of the link: 0",
        "a link: 1",
        "renameat: 0",
        "from the root: 0",
        "an absolute path: 0",
        "a bad descriptor: -1 Bad file descriptor",
        "a file: -1 Not a directory",
        "fchdir to a file: -1 Not a directory",
        "fchdir: 0",
        "/t/sub",
        "entries, twice: 8",
        "its descriptor closes in a program: 1",
        "unlinkat: 0",
        "unlinkat of a full directory: -1 Directory not empty",
        "unlinkat of a directory: 0",
        "in one that is gone: -1 No such file or directory",
        "up from there: -1 No such file or directory",
        "flags: 20481",
        "read of an empty pipe: -1 Resource temporarily unavailable",
        "poll: 0 4",
        "write of 1700: 1700",
        "poll: 65 0",
        "write of 401, which would not be whole: -1 Resource temporarily unavailable",
        "write of 400: 400",
        "write of 3000, as much as fits: 600",
        "the rest: 2100",
        "poll with no writer: 17",
        "the end: 0",
        "poll with no reader: 12",
        "poll of a closed one: 32, of none: 0, of a file: 0",
        "90 lines, 0 mixed",
        "read of the master: -1 Resource temporarily unavailable",
        "read of the slave: -1 Resource temporarily unavailable",
        "write of 600 to the master: 512",
        "and one more: -1 Resource temporarily unavailable",
        "poll: 0",
        "but Ctrl-C goes in: 1",
        "poll: 1 5",
        "the slave writes 11 times, poll: 0",
        "select: 2",
        "0 1 1",
        "nothing comes: 0",
        "0",
        "a child writes: 1",
        "a closed one: -1 Bad file descriptor",
        "pselect with a signal: -1 Interrupted system call",
        "blocked again: 1",
        "and without one: 0",
        "blocked again: 1",
        "sysconf: 81 2187 -1",
        "descriptors: 81",
        "pathconf: 512",
        "of nothing: -1 No such file or directory",
        "another name: -1 Invalid argument",
        "rb: abcdef",
        "x: 1",
        "fdopen: 1",
    ];
    assert_eq!(output.lines().collect::<Vec<_>>(), expected);
}

/// Pseudo-terminals, `/dev/tty`, and what closes when a program runs
/// (ADR-0089).
#[test]
fn pseudo_terminals() {
    let (stop, output) = run("pty");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "/dev/pts/0, /dev/pts/0\n\
         starts: /dev/pts/0, leader 1, front 1, 10 by 40^M^J\n\
         echo: one\n\
         a line: ^M^J<one>^M^J\n\
         echo: tx\n\
         erased: ^H ^Hwo^M^J<two>^M^J\n\
         echo: gone\n\
         Ctrl-C: ^C^M^JInterrupted system call^M^J\n\
         front: 1\n\
         quiet: 4\n\
         Ctrl-D: end after 2^M^J\n\
         child: exit 3\n\
         over: 17\n\
         read: Input/output error\n\
         raw: 5000 in 50 lines\n\
         writer: exit 0\n\
         as typed: 3 13\n\
         no master: read 0, write Input/output error\n\
         slave alone: Input/output error\n\
         starts: up^M^J\n\
         hung up: signal 1\n\
         8 at once, then No space left on device\n\
         another user: Permission denied\n\
         no terminal: No such device or address\n\
         O_NOCTTY: -1, then 1\n\
         other: exit 0\n\
         3: Bad file descriptor, 4: ok\n"
    );
}

/// Stopping and continuing, what starts a call again, `siginfo_t`, sessions and
/// the background (ADR-0088).
#[test]
fn jobs_and_sessions() {
    let (stop, output) = run_typing("jobs", 0, b"z\n", |system, _| system.run(Some(LIMIT)));
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "SIGSTOP: stopped by 19\n\
         told once: 0\n\
         a stopped one waits: 0\n\
         then: signal 15\n\
         SIGTSTP: stopped by 20\n\
         SIGCONT: continued\n\
         SIGTTIN: stopped by 21\n\
         SIGKILL: signal 9\n\
         orphan: went on\n\
         orphan: exit 0\n\
         left behind: hup 1\n\
         SA_RESTART: read 1 'x', 1 signal\n\
         without: Interrupted system call\n\
         nanosleep: Interrupted system call\n\
         poll: Interrupted system call\n\
         asleep: stopped by 19\n\
         slept its time: exit 7\n\
         reading: stopped by 19\n\
         read on: exit 8\n\
         from me: 1, code 0\n\
         SIGCHLD: 1, code 1, status 9\n\
         stopped: code 5, status 19\n\
         SA_NOCLDSTOP: 0\n\
         killed: code 2, status 9\n\
         a fault at 12345: exit 5\n\
         no zombies: No child processes\n\
         pending: 1 0\n\
         pending: 0\n\
         leader: 1 1\n\
         setsid: Operation not permitted\n\
         setpgid of a leader: Operation not permitted\n\
         setpgid after a program: Permission denied\n\
         a new session: 1, terminal: Inappropriate ioctl for device\n\
         the terminal of another: Operation not permitted\n\
         its group: Operation not permitted\n\
         read in the background: stopped by 21\n\
         z\n\
         write with TOSTOP: stopped by 22\n\
         shown late\n\
         reading behind: Input/output error\n\
         without: exit 0\n\
         tcsetpgrp in the background: stopped by 22\n\
         a group of nobody: Operation not permitted\n"
    );
}

/// Runs `system` until its output contains `text`; returns how it
/// stopped if it stopped first.
fn run_until(system: &mut System<Typed, Vec<u8>>, text: &str) -> std::io::Result<Option<Stop>> {
    loop {
        let stop = system.run(Some(system.steps() + 100_000))?;
        if stop != Stop::StepLimit || system.steps() >= LIMIT {
            return Ok(Some(stop));
        }
        if String::from_utf8_lossy(system.board().console.output().as_slice()).contains(text) {
            return Ok(None);
        }
    }
}

/// The window size of the console and `SIGWINCH` (ADR-0046): the host's
/// terminal is 30 by 100, then 40 by 120 once the program is ready.
#[test]
fn the_window_size() {
    let (stop, output) = run_with("terminal", 0, |system| {
        system.window_size().set(30, 100);
        loop {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
            if String::from_utf8_lossy(system.board().console.output().as_slice()).contains("ready")
            {
                break;
            }
        }
        system.window_size().set(40, 120);
        system.run(Some(LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "host: 0 30x100 0 0, 0 SIGWINCH\n\
         set: 0\n\
         set: 0 10x40 0 0, 1 SIGWINCH\n\
         set again: 0\n\
         same: 0 10x40 0 0, 1 SIGWINCH\n\
         ready\n\
         resized: 0 40x120 0 0, 2 SIGWINCH\n\
         bad request: -1\n"
    );
}

/// The screen, the pointer and `poll` (ADR-0055): the program draws, then
/// waits for the mouse, which moves and presses its left button.
#[test]
fn the_screen_and_the_pointer() {
    use tvm::screen::{PointerEvent, pixel};
    let mut picture = None;
    let mut after = None;
    let (stop, output) = run_with("screen", 0, |system| {
        if let Some(stop) = run_until(system, "ready")? {
            return Ok(stop);
        }
        picture = Some(system.picture());
        system.push_pointer(PointerEvent::Move { x: 5, y: 6 });
        system.push_pointer(PointerEvent::Press {
            x: 5,
            y: 6,
            button: 1,
        });
        let stop = system.run(Some(LIMIT));
        after = Some(system.picture());
        stop
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "size: 0 1024x768\n\
         draw: 138 of 138\n\
         bad weight: -1 Invalid argument\n\
         bad command: -1 Invalid argument\n\
         cursor: 0\n\
         nothing yet: 0 0 0\n\
         ready\n\
         pointer: 1 0 1\n\
         event 1 at 5,6 button 0 buttons 0\n\
         event 2 at 5,6 button 1 buttons 1\n"
    );
    let picture = picture.expect("the program got ready");
    let at = |x: i64, y: i64| i64::from(picture.pixels[(y * WIDTH_PIXELS + x) as usize].value());
    let (black, white) = (pixel(-13, -13, -13), pixel(13, 13, 13));
    assert_eq!(
        [at(9, 20), at(10, 20), at(12, 21), at(13, 21)],
        [black, white, white, black]
    );
    // The glyph: red, green, and the black it leaves.
    assert_eq!(
        [at(0, 0), at(1, 0), at(2, 0)],
        [pixel(13, -13, -13), pixel(-13, 13, -13), black]
    );
    // The image, and its copy.
    assert_eq!(
        [at(100, 100), at(101, 100), at(100, 101), at(101, 101)],
        [1, 2, 3, 4]
    );
    assert_eq!([at(200, 200), at(201, 201)], [1, 4]);
    // White over black at a weight of 9: (9 × 13 − 18 × 13) / 27 = −4.33…, so −4.
    assert_eq!(at(300, 300), pixel(-4, -4, -4));
    let cursor = picture.cursor.expect("a cursor");
    assert_eq!((cursor.x, cursor.y, cursor.mask[0]), (-1, -1, 1));
    // The kernel moves the cursor's hot spot, (1, 1), to the pointer.
    let cursor = after.and_then(|p| p.cursor).expect("a cursor");
    assert_eq!((cursor.x, cursor.y), (4, 5));
}

/// `SCREEN_CLIP` (ADR-0058) cuts every command at the edges of its
/// rectangle, lists may take many pages, and a wrong command ends one.
#[test]
fn the_screen_clips() {
    let mut picture = None;
    let (stop, output) = run_with("clip", 0, |system| {
        let stop = system.run(Some(LIMIT));
        picture = Some(system.picture());
        stop
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "clips: 1\n\
         long: 1\n\
         images: 1\n\
         bad color: -1 Invalid argument\n\
         cut short: -1 Invalid argument\n\
         not a word: -1 Invalid argument\n\
         not mapped: -1 Bad address\n"
    );
    let picture = picture.expect("the program ran");
    let at = |x: i64, y: i64| picture.pixels[(y * WIDTH_PIXELS + x) as usize].value();
    let mut colors = std::collections::BTreeSet::new();
    for y in -10..30 {
        for x in -10..30 {
            let inside = (0..20).contains(&x) && (0..20).contains(&y);
            let whole = at(100 + x, 100 + y);
            assert_eq!(at(200 + x, 100 + y), if inside { whole } else { 0 });
            assert_eq!(at(300 + x, 100 + y), 0);
            if x >= 10 && y >= 10 {
                // The square at (−10, −10) of the screen.
                let shown = if inside { whole } else { 0 };
                assert_eq!(at(x - 10, y - 10), shown, "{x} {y}");
            }
            colors.insert(whole);
        }
    }
    assert!(colors.len() > 50, "every command drew");
    for i in 0..400 {
        assert_eq!(i64::from(at(i % 40 * 2, 200 + i / 40 * 2)), i + 1);
    }
    for i in 0..30 {
        for p in [0, 37, 99] {
            let (x, y) = (i * 12 + p % 10, 300 + p / 10);
            assert_eq!(i64::from(at(x, y)), p * 190 - 9000);
        }
    }
    assert_eq!((at(0, 350), at(1, 350)), (77, 0));
}

/// What drawing costs, for ADR-0055 and ADR-0058.
#[test]
#[ignore = "a tool: prints what drawing costs"]
fn the_cost_of_drawing() {
    eprintln!("{}", run("cost").1);
}

/// Paint alone (ADR-0075), without the window server: the window of Paint on the desk, with a white
/// picture; a stroke of the pencil draws, and Alt Q ends it, without a
/// cursor.
#[test]
fn paint_draws_with_the_mouse() {
    use tvm::screen::{PointerEvent, pixel};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/paint_alone.to");
    let paint = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut after = None;
    let (stop, output) = run_program(&paint, 0, b"", |system, input| {
        let white = pixel(13, 13, 13);
        let whites = |s: &System<Typed, Vec<u8>>| {
            s.picture()
                .pixels
                .iter()
                .filter(|p| i64::from(p.value()) == white)
                .count()
        };
        while whites(system) < 150_000 {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        let before = whites(system);
        // The picture is at the middle of the screen.
        for e in [
            PointerEvent::Press {
                x: 400,
                y: 200,
                button: 1,
            },
            PointerEvent::Move { x: 450, y: 250 },
            PointerEvent::Release {
                x: 500,
                y: 250,
                button: 1,
            },
        ] {
            system.push_pointer(e);
            settle(system)?;
        }
        let drawn = before - whites(system);
        assert!(drawn > 200, "{drawn} pixels drawn");
        // And with the keys (ADR-0109): down, five steps of ten pixels, and up.
        input.type_in(b" \x1b[1;2A\x1b[1;2A\x1b[1;2A\x1b[1;2A\x1b[1;2A ");
        settle(system)?;
        let more = before - whites(system) - drawn;
        assert!(more > 80, "{more} pixels drawn by keys");
        input.type_in(b"\x1bq");
        let stop = system.run(Some(system.steps() + LIMIT));
        after = Some(system.picture());
        stop
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let after = after.expect("paint quit");
    assert_eq!(after.cursor, None);
}

/// Runs `system` until it waits for input, which takes it some time with
/// nothing to do, and returns the instructions it took to get there.
fn settle(system: &mut System<Typed, Vec<u8>>) -> std::io::Result<u64> {
    settle_after(system, 1_000_000)
}

/// The same where a program may start, or several work one after the other: the
/// desktop (ADR-0099).
fn settle_desk(system: &mut System<Typed, Vec<u8>>) -> std::io::Result<u64> {
    settle_after(system, 15_000_000)
}

/// Runs `system` until its picture stays the same for `quiet` steps, and returns
/// how many it took to get there.
fn settle_after(system: &mut System<Typed, Vec<u8>>, quiet: u64) -> std::io::Result<u64> {
    // A look copies the picture, so a long wait has fewer.
    let look = (quiet / 150).max(20_000);
    let start = system.steps();
    let mut last = (system.picture(), start);
    while system.steps() < last.1 + quiet {
        if system.run(Some(system.steps() + look))? != Stop::StepLimit {
            break;
        }
        let picture = system.picture();
        if picture != last.0 {
            last = (picture, system.steps());
        }
    }
    Ok(last.1 - start)
}

/// Runs `system` until its picture, apart from the cursor, is not `before`,
/// then settles: for what takes longer to start drawing than `settle` waits.
fn settle_changed(
    system: &mut System<Typed, Vec<u8>>,
    before: &tvm::screen::Picture,
) -> std::io::Result<u64> {
    settle_changed_after(system, before, 1_000_000)
}

/// The same on the desktop.
fn settle_desk_changed(
    system: &mut System<Typed, Vec<u8>>,
    before: &tvm::screen::Picture,
) -> std::io::Result<u64> {
    settle_changed_after(system, before, 15_000_000)
}

fn settle_changed_after(
    system: &mut System<Typed, Vec<u8>>,
    before: &tvm::screen::Picture,
    quiet: u64,
) -> std::io::Result<u64> {
    let start = system.steps();
    while system.picture().pixels == before.pixels {
        assert!(system.steps() < start + LIMIT, "the picture stays the same");
        if system.run(Some(system.steps() + 20_000))? != Stop::StepLimit {
            break;
        }
    }
    settle_after(system, quiet)?;
    Ok(system.steps() - start)
}

/// Has a test program paint everything again, which Ctrl-R asks for, and waits
/// for all of it: where the picture is right, nothing on it says when it ends.
fn repaint(system: &mut System<Typed, Vec<u8>>, input: &Typed) -> std::io::Result<()> {
    input.type_in(b"\x12");
    system.run(Some(system.steps() + 4_000_000))?;
    settle(system)?;
    Ok(())
}

/// Writes a picture as a PPM file to `$TOS_PICTURES/NAME.ppm`, to look at.
fn keep(name: &str, picture: &tvm::screen::Picture) {
    let Some(dir) = std::env::var_os("TOS_PICTURES") else {
        return;
    };
    let mut out = format!("P6 {} {} 255\n", picture.width, picture.height).into_bytes();
    for p in picture.to_rgb() {
        out.extend(&p.to_be_bytes()[1..]);
    }
    std::fs::write(Path::new(&dir).join(format!("{name}.ppm")), out).expect("the directory exists");
}

/// A face of `os/fonts/noto-sans.txt`: the height of its line, how far a blank
/// goes, and for each character its top row, its left column, how far the next
/// one is and its rows of pixels.
struct Face {
    height: i64,
    blank: i64,
    glyphs: std::collections::HashMap<char, (i64, i64, i64, Vec<String>)>,
}

fn faces() -> Vec<Face> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts/noto-sans.txt");
    let text = std::fs::read_to_string(path).expect("the font");
    let mut faces: Vec<Face> = Vec::new();
    let mut rows: Option<char> = None;
    let number = |t: &str| t.parse::<i64>().expect("a number");
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        if words[0] == "face" {
            faces.push(Face {
                height: number(words[2]),
                blank: number(words[3]),
                glyphs: std::collections::HashMap::new(),
            });
        } else if words[0] == "char" {
            let c = words[1].chars().next().expect("a character");
            let glyph = (
                number(words[2]),
                number(words[3]),
                number(words[4]),
                Vec::new(),
            );
            faces.last_mut().expect("a face").glyphs.insert(c, glyph);
            rows = Some(c);
        } else if line.is_empty() {
            rows = None;
        } else if let Some(c) = rows {
            let face = faces.last_mut().expect("a face");
            face.glyphs
                .get_mut(&c)
                .expect("its character")
                .3
                .push(line.into());
        }
    }
    faces
}

/// Every letter of the kit over pixels (ADR-0063) is on the screen as it is
/// drawn in the font, with the five levels of its edges: pixel by pixel, in
/// each face and over two backgrounds.
#[test]
fn letters_are_as_drawn() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/letters.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, input| {
        while i64::from(system.picture().pixels[0].value()) != look::SURFACE {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        let picture = system.picture();
        keep("letters", &picture);
        let faces = faces();
        assert_eq!(faces.len(), 5);
        // The face of each group of lines, its ink and its paper, by channel.
        let dark = [-10; 3];
        let groups = [
            (0, dark, [10; 3]),
            (1, dark, [10; 3]),
            (2, dark, [10; 3]),
            (0, [9, 4, -10], [-12, -4, 9]),
            (3, dark, [10; 3]),
            (4, dark, [10; 3]),
        ];
        let mut top = 0;
        let mut inked = 0;
        for (face, ink, paper) in groups {
            let face = &faces[face];
            let line = |a: u32, b: u32| (a..=b).filter_map(char::from_u32).collect::<String>();
            let mut lines = vec![line(32, 63), line(64, 95), line(96, 126)];
            if face.height < 32 {
                lines.extend([line(0xc0, 0xff), line(0x100, 0x13f), line(0x140, 0x17f)]);
                lines.push("ȘșȚț‘’“”„–—…•€™←→≤".to_owned());
            }
            for text in lines {
                let mut want = vec![0; (1000 * face.height) as usize];
                let mut x = 0;
                for c in text.chars() {
                    let Some((row, left, advance, rows)) = face.glyphs.get(&c) else {
                        x += face.blank;
                        continue;
                    };
                    for (y, line) in (*row..).zip(rows) {
                        for (dx, level) in (*left..).zip(line.chars()) {
                            let level = ".123#".find(level).expect("a level");
                            if level > 0 {
                                want[(y * 1000 + x + dx) as usize] = level as i64;
                            }
                        }
                    }
                    x += advance;
                }
                for y in 0..face.height {
                    for x in 0..1000 {
                        let level = want[(y * 1000 + x) as usize];
                        inked += level.signum();
                        let channel = |i: usize| (level * ink[i] + (4 - level) * paper[i]) / 4;
                        let color = tvm::screen::pixel(channel(0), channel(1), channel(2));
                        let at = (top + 1 + y) * WIDTH_PIXELS + 10 + x;
                        let found = i64::from(picture.pixels[at as usize].value());
                        assert_eq!(found, color, "{text}, row {y}, column {x}");
                    }
                }
                top += face.height + 2;
            }
        }
        assert!(inked > 10_000, "{inked} pixels of letters");
        input.type_in(b"\x03"); // logs out
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// The controls of the kit in pixels (ADR-0058). What a key changes is
/// painted alone, and must leave what painting everything leaves.
#[test]
fn the_canvas_paints_only_what_changed() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/canvas.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, input| {
        while i64::from(system.picture().pixels[0].value()) != look::SURFACE {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        let picture = system.picture();
        keep("gallery", &picture);
        let at =
            |x: i64, y: i64| i64::from(picture.pixels[(y * WIDTH_PIXELS + x) as usize].value());
        // The bar of the key window's title, the ring around the field that
        // gets the keys, and the list's selected line.
        assert_eq!(
            [at(70, 50), at(140, 78), at(200, 160)],
            [look::TITLE_KEY, look::ACCENT, look::IDLE]
        );
        let keys = [
            "A",
            "d",
            "a",
            "\x1b[D",
            "X",
            "\x7f",
            "a longer name than fits",
            "\t",
            " ",
            "\t",
            "\x1b[B",
            "\x1b[B",
            "\x1b[6~",
            "\t",
            "\x1b[B",
            "\x1b[6~",
            "\x1b[F",
            "\t",
            "\r",
            "e",
            "\t",
            "\x1b[C",
            "\r",
        ];
        for (i, key) in keys.into_iter().enumerate() {
            input.type_in(key.as_bytes());
            let took = settle(system)?;
            let alone = system.picture();
            keep(&format!("gallery-{i}"), &alone);
            input.type_in(b"\x12");
            let all = settle(system)?;
            assert!(system.picture() == alone, "after {key:?}");
            eprintln!("{key:?}: {took} instructions, all: {all}");
        }
        input.type_in(b"\x1bq");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// A picture in a window (ADR-0075): what a key draws on it is painted alone,
/// and leaves what painting everything leaves. A dot costs little.
#[test]
fn the_canvas_paints_what_changed_in_a_picture() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/image.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, input| {
        while i64::from(system.picture().pixels[0].value()) != look::SURFACE {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        // The picture is white, and its top left pixel the first white one.
        let white = 13 * 729 + 13 * 27 + 13;
        let first = system
            .picture()
            .pixels
            .iter()
            .position(|p| i64::from(p.value()) == white);
        let origin = first.expect("a white pixel") as i64;
        let (ox, oy) = (origin % WIDTH_PIXELS, origin / WIDTH_PIXELS);
        let (w, h) = (300, 200);
        let grab = |s: &System<Typed, Vec<u8>>| -> Vec<i64> {
            let picture = s.picture();
            let mut out = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    let at = ((oy + y) * WIDTH_PIXELS + ox + x) as usize;
                    out.push(i64::from(picture.pixels[at].value()));
                }
            }
            out
        };
        let mut seen: Vec<Vec<i64>> = Vec::new();
        let mut dots = Vec::new();
        for (i, key) in [
            "d", "l", "r", "e", "E", "f", "t", "d", "p", "d", "o", "d", "m", "d",
        ]
        .into_iter()
        .enumerate()
        {
            // Until the picture changes, then until it stops changing.
            let before = system.picture();
            let start = system.steps();
            input.type_in(key.as_bytes());
            while system.picture().pixels == before.pixels {
                assert!(system.steps() < start + LIMIT, "{key:?} changes nothing");
                system.run(Some(system.steps() + 20_000))?;
            }
            let took = system.steps() - start + settle(system)?;
            let alone = system.picture();
            keep(&format!("image-{i:02}"), &alone);
            input.type_in(b"\x12");
            let all = settle(system)?;
            assert!(system.picture() == alone, "after {i}, {key:?}");
            eprintln!("{key:?}: {took} instructions, all: {all}");
            if key == "d" {
                dots.push(took);
            }
            if i < 6 {
                seen.push(grab(system));
            }
        }
        check_shapes(&seen, w, h);
        // A dot of the pen, in a picture under another window too.
        for took in dots {
            assert!(took < 1_000_000, "a dot took {took}");
        }
        input.type_in(b"\x1bq");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// Checks the shapes of `image.to` against models written here: a line as
/// Bresenham's, a filled ellipse by its equation, and a fill by a search.
/// `seen` holds the picture after each of its first six keys.
fn check_shapes(seen: &[Vec<i64>], w: i64, h: i64) {
    let red = 13 * 729 - 13 * 27 - 13;
    let blue = -11 * 729 - 27 + 13;
    let green = 13 * 27;
    let white = 13 * 729 + 13 * 27 + 13;
    let index = |x: i64, y: i64| (y * w + x) as usize;
    // The line from (5, 190) to (290, 10), a pen of 3: a square at each step.
    let mut line = vec![false; (w * h) as usize];
    let (mut x, mut y, x1, y1) = (5i64, 190i64, 290i64, 10i64);
    let (dx, dy) = ((x1 - x).abs(), -(y1 - y).abs());
    let (sx, sy) = ((x1 - x).signum(), (y1 - y).signum());
    let mut error = dx + dy;
    loop {
        for (ax, ay) in (-1..2).flat_map(|a| (-1..2).map(move |b| (x + a, y + b))) {
            if (0..w).contains(&ax) && (0..h).contains(&ay) {
                line[index(ax, ay)] = true;
            }
        }
        if (x, y) == (x1, y1) {
            break;
        }
        let twice = 2 * error;
        if twice >= dy {
            error += dy;
            x += sx;
        }
        if twice <= dx {
            error += dx;
            y += sy;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let was = seen[0][index(x, y)];
            let expected = if line[index(x, y)] { blue } else { was };
            assert_eq!(seen[1][index(x, y)], expected, "the line at ({x}, {y})");
        }
    }
    // The filled ellipse in the box at (160, 140) of 40 × 50: a pixel is in
    // when (2x − cx)² h² + (2y − cy)² w² ≤ w² h², centers doubled.
    let (bx, by, bw, bh) = (160i64, 140i64, 40i64, 50i64);
    let (cx, cy) = (2 * bx + bw - 1, 2 * by + bh - 1);
    for y in by..by + bh {
        let dy = 2 * y - cy;
        let inside: Vec<i64> = (bx..bx + bw)
            .filter(|x| (2 * x - cx).pow(2) * bh * bh + dy * dy * bw * bw <= bw * bw * bh * bh)
            .collect();
        for x in bx..bx + bw {
            // A row too thin to hold a pixel by the equation keeps its middle one.
            let middle = inside.is_empty() && x == cx / 2;
            let expected = if inside.contains(&x) || middle {
                red
            } else {
                white
            };
            assert_eq!(seen[4][index(x, y)], expected, "the ellipse at ({x}, {y})");
        }
    }
    // The fill from (80, 80): what touches it, across or down, in its color.
    let before = &seen[4];
    let old = before[index(80, 80)];
    let mut filled = vec![false; (w * h) as usize];
    let mut todo = vec![(80i64, 80i64)];
    while let Some((x, y)) = todo.pop() {
        if !(0..w).contains(&x) || !(0..h).contains(&y) {
            continue;
        }
        if filled[index(x, y)] || before[index(x, y)] != old {
            continue;
        }
        filled[index(x, y)] = true;
        todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
    }
    let mut count = 0;
    for y in 0..h {
        for x in 0..w {
            let expected = if filled[index(x, y)] {
                green
            } else {
                before[index(x, y)]
            };
            count += usize::from(filled[index(x, y)]);
            assert_eq!(seen[5][index(x, y)], expected, "the fill at ({x}, {y})");
        }
    }
    assert!(count > 5_000, "{count} pixels filled");
}

/// Sends `events`, one at a time as moves that come together count as one,
/// then types `keys`; keeps the picture as `NAME`, and checks that painting
/// everything leaves the same. Returns the most instructions an event took.
/// `slow` waits for the picture to change, for what takes long to start.
fn paint_step(
    system: &mut System<Typed, Vec<u8>>,
    input: &Typed,
    name: &str,
    events: Vec<tvm::screen::PointerEvent>,
    keys: &[u8],
    slow: bool,
) -> std::io::Result<u64> {
    let mut most = 0;
    for e in events {
        let start = system.steps();
        let before = system.picture();
        system.push_pointer(e);
        let waited = if slow && matches!(e, tvm::screen::PointerEvent::Press { .. }) {
            settle_changed(system, &before)?
        } else {
            system.steps() - start + settle(system)?
        };
        most = most.max(waited);
    }
    if !keys.is_empty() {
        let start = system.steps();
        let before = system.picture();
        input.type_in(keys);
        settle_changed(system, &before)?;
        most = most.max(system.steps() - start);
    }
    let alone = system.picture();
    keep(name, &alone);
    // Painting everything copies the whole picture, and takes longer to start
    // than settle waits.
    repaint(system, input)?;
    assert!(system.picture() == alone, "after {name}");
    Ok(most)
}

/// Saves the picture of Paint under the name that Save As offers, replaces it
/// with a new one, and opens the file again, which Open offers to find in
/// /home (ADR-0076). The picture's top left pixel is at (`ox`, `oy`).
fn save_and_open(
    system: &mut System<Typed, Vec<u8>>,
    input: &Typed,
    ox: i64,
    oy: i64,
) -> std::io::Result<()> {
    let white = 13 * 729 + 13 * 27 + 13;
    let picture = |s: &System<Typed, Vec<u8>>| {
        let p = s.picture();
        (0..352)
            .map(|y| p.pixels[((oy + y) * WIDTH_PIXELS + ox + 300) as usize])
            .collect::<Vec<_>>()
    };
    let drawn = picture(system);
    // While an alert is shown, Ctrl-R would go to it: keys alone.
    let typed = |system: &mut System<Typed, Vec<u8>>, keys: &[u8]| {
        let before = system.picture();
        input.type_in(keys);
        settle_changed(system, &before)
    };
    typed(system, b"\x1bS")?;
    let took = typed(system, b"\r")?;
    eprintln!("saving: {took} instructions");
    paint_step(system, input, "paint-saved", vec![], b"", false)?;
    paint_step(system, input, "paint-new", vec![], b"\x1bn", false)?;
    let corner = ((oy + 340) * WIDTH_PIXELS + ox + 500) as usize;
    assert_eq!(i64::from(system.picture().pixels[corner].value()), white);
    typed(system, b"\x1bo")?;
    typed(system, b"Untitled.ppm")?;
    settle(system)?;
    // Reading the file draws nothing for a while.
    let start = system.steps();
    input.type_in(b"\r");
    for turn in 0.. {
        if picture(system) == drawn {
            break;
        }
        if turn == 3000 {
            keep("paint-not-opened", &system.picture());
            panic!("the picture of the file");
        }
        let stop = system.run(Some(system.steps() + 100_000))?;
        assert_eq!(stop, Stop::StepLimit, "Paint stopped");
    }
    settle(system)?;
    eprintln!("opening: {} instructions", system.steps() - start);
    paint_step(system, input, "paint-opened", vec![], b"", false)?;
    Ok(())
}

/// The window of Paint (ADR-0075, ADR-0076): each tool draws, Undo takes a
/// stroke back, and after each event the picture is the one that painting
/// everything leaves. The picture is saved, a new one replaces it, and the
/// file brings it back.
#[test]
fn paint_draws_in_a_window() {
    use tvm::screen::PointerEvent;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/paint.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, input| {
        while i64::from(system.picture().pixels[0].value()) != look::SURFACE {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        keep("paint-0", &system.picture());
        // The picture is white, and its top left pixel the first white one
        // with white 100 pixels to its right and below it: not a letter.
        let white = 13 * 729 + 13 * 27 + 13;
        let shown = system.picture();
        let is_white = |i: i64| i64::from(shown.pixels[i as usize].value()) == white;
        let first = (0..WIDTH_PIXELS * 600)
            .find(|&i| is_white(i) && is_white(i + 100) && is_white(i + 100 * WIDTH_PIXELS));
        let origin = first.expect("a white picture");
        let (ox, oy) = (origin % WIDTH_PIXELS, origin / WIDTH_PIXELS);
        let at = |s: &System<Typed, Vec<u8>>, x: i64, y: i64| {
            i64::from(s.picture().pixels[((oy + y) * WIDTH_PIXELS + ox + x) as usize].value())
        };
        // The tools, one under the other at the left, and the swatches under
        // the picture, in its coordinates.
        let button = |t: i64| (-22, 20 + 28 * t);
        let swatch = |n: i64| (-32 + 18 * n + 8, 363);
        let press = |(x, y): (i64, i64)| PointerEvent::Press {
            x: ox + x,
            y: oy + y,
            button: 1,
        };
        let release = |(x, y): (i64, i64)| PointerEvent::Release {
            x: ox + x,
            y: oy + y,
            button: 1,
        };
        let drag = |(x, y): (i64, i64)| PointerEvent::Move {
            x: ox + x,
            y: oy + y,
        };
        let click = |p| vec![press(p), release(p)];
        let stroke = |a, b, c| vec![press(a), drag(b), drag(c), release(c)];
        let red = 13 * 729 - 13 * 27 - 13;
        let black = -(13 * 729 + 13 * 27 + 13);
        let steps: Vec<(&str, Vec<PointerEvent>, &[u8])> = vec![
            ("pencil", stroke((10, 10), (60, 30), (100, 20)), b""),
            ("line tool", click(button(2)), b""),
            ("line", stroke((20, 200), (150, 150), (300, 100)), b""),
            ("red", click(swatch(18)), b""),
            ("rectangle tool", click(button(3)), b""),
            ("rectangle", stroke((40, 60), (120, 100), (200, 160)), b""),
            ("ellipse tool", click(button(4)), b""),
            ("ellipse", stroke((250, 150), (300, 200), (350, 250)), b""),
            ("fill tool", click(button(5)), b""),
            ("fill", click((100, 80)), b""),
            ("black", click(swatch(0)), b""),
            ("text tool", click(button(6)), b""),
            ("text", click((60, 300)), b"Hi"),
            ("return", vec![], b"\r"),
            ("undo", vec![], b"\x1bz"),
            ("redo", vec![], b"\x1bZ"),
            ("undo again", vec![], b"\x1bz"),
        ];
        for (i, (what, events, keys)) in steps.into_iter().enumerate() {
            let name = format!("paint-{:02}", i + 1);
            let most = paint_step(system, input, &name, events, keys, what == "fill")?;
            eprintln!("{what}: at most {most} instructions an event");
            if what == "pencil" {
                // Its draft, five seconds later, and the next in some minutes.
                system.run(Some(system.steps() + 35_000_000))?;
            }
            match what {
                "pencil" => assert_eq!([at(system, 10, 10), at(system, 100, 20)], [black, black]),
                "line" => assert_eq!(at(system, 300, 100), black),
                "rectangle" => assert_eq!([at(system, 40, 60), at(system, 120, 100)], [red, white]),
                "ellipse" => assert_eq!([at(system, 251, 200), at(system, 251, 151)], [red, white]),
                "fill" => assert_eq!([at(system, 100, 80), at(system, 400, 40)], [red, white]),
                _ => {}
            }
        }
        // Before the text, after the undo, and after the redo, the letters.
        let text = |s: &System<Typed, Vec<u8>>| {
            (295..315)
                .flat_map(|y| (60..80).map(move |x| (x, y)))
                .filter(|&(x, y)| at(s, x, y) != white)
                .count()
        };
        assert_eq!(text(system), 0, "the text was undone");
        paint_step(system, input, "paint-redo", vec![], b"\x1bZ", false)?;
        assert!(text(system) > 10, "the text again");
        // A fill of the white around everything: most of the picture.
        paint_step(system, input, "paint-fill-tool", vec![], b"\x1b6", false)?;
        let most = paint_step(system, input, "paint-fill", click((500, 340)), b"", true)?;
        eprintln!("a fill of most of the picture: {most} instructions");
        assert!(most < 40_000_000, "{most}");
        assert_eq!(at(system, 500, 340), black);
        save_and_open(system, input, ox, oy)?;
        input.type_in(b"\x1bq");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// Windows in pixels (ADR-0058): a click brings one to the front, its title
/// drags it, also partly off the screen, and its box closes it. After each
/// event the picture is the one that painting everything leaves.
#[test]
fn windows_move_overlap_and_close() {
    use tvm::screen::PointerEvent;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/canvas.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, input| {
        while i64::from(system.picture().pixels[0].value()) != look::SURFACE {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        let at = |s: &System<Typed, Vec<u8>>, x: i64, y: i64| {
            i64::from(s.picture().pixels[(y * WIDTH_PIXELS + x) as usize].value())
        };
        let press = |x, y| PointerEvent::Press { x, y, button: 1 };
        let release = |x, y| PointerEvent::Release { x, y, button: 1 };
        let drag = |x, y| PointerEvent::Move { x, y };
        // A pixel of the title bar of the window "Under", at (400, 300), and
        // of the gallery's, at (60, 40).
        assert_eq!(
            [at(system, 590, 305), at(system, 70, 45)],
            [look::TITLE_IDLE, look::TITLE_KEY]
        );
        let events = [
            ("front", press(550, 310)),
            ("down", release(550, 310)),
            ("drag", press(550, 310)),
            ("drag", drag(540, 305)),
            ("drag", drag(450, 250)),
            ("drag", drag(300, 120)),
            ("off the left", drag(5, 60)),
            ("off the bottom", drag(400, 767)),
            ("back", drag(560, 420)),
            ("dropped", release(560, 420)),
            ("not held", drag(100, 400)),
            ("gallery", press(70, 45)),
            ("gallery", drag(90, 65)),
            ("gallery", release(90, 65)),
            ("under", press(560, 425)),
            ("under", release(560, 425)),
        ];
        for (i, (what, event)) in events.into_iter().enumerate() {
            system.push_pointer(event);
            let took = settle(system)?;
            let alone = system.picture();
            keep(&format!("windows-{i:02}"), &alone);
            input.type_in(b"\x12");
            let all = settle(system)?;
            assert!(
                system.picture().pixels == alone.pixels,
                "after {i}, {what}, {event:?}"
            );
            eprintln!("{what} {event:?}: {took} instructions, all: {all}");
        }
        // Forty moves at once are drawn as a few.
        system.push_pointer(press(90, 65));
        for i in 0..40 {
            system.push_pointer(drag(90 + i, 65 + i / 2));
        }
        system.push_pointer(release(129, 84));
        let took = settle(system)?;
        eprintln!("40 moves: {took} instructions");
        assert!(took < 3_000_000, "{took}");
        assert_eq!(
            [at(system, 125, 84), at(system, 82, 62)],
            [look::TITLE_KEY, look::SURFACE]
        );
        // The box in the corner of "Under", at (586, 416), closes it when the
        // button goes up on it. A click on the title brings it to the front.
        for event in [press(560, 430), release(560, 430)] {
            system.push_pointer(event);
        }
        for event in [press(594, 424), drag(300, 300), release(300, 300)] {
            system.push_pointer(event);
        }
        settle(system)?;
        keep("windows-open", &system.picture());
        let before = system.picture();
        for event in [press(594, 424), release(594, 424)] {
            system.push_pointer(event);
        }
        settle(system)?;
        keep("windows-closed", &system.picture());
        assert_eq!(
            i64::from(before.pixels[420 * WIDTH_PIXELS as usize + 587].value()),
            look::TITLE_KEY
        );
        assert_eq!(at(system, 587, 420), look::SURFACE, "the window closed");
        // The field has the keys, and passes Ctrl-C on.
        input.type_in(b"\x03");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// The table, the tabs and the choice from a list in pixels (ADR-0059). After
/// each event the picture is the one that painting everything leaves.
#[test]
#[expect(clippy::too_many_lines, reason = "one session, step after step")]
fn the_gallery_paints_only_what_changed() {
    use tvm::screen::PointerEvent;
    enum Do {
        Key(&'static str),
        Click(i64, i64),
        Wheel(i64, i64),
        Press(i64, i64),
        Move(i64, i64),
        Release(i64, i64),
    }
    use Do::{Click, Key, Move, Press, Release, Wheel};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/gallery.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, input| {
        while i64::from(system.picture().pixels[0].value()) != look::SURFACE {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        let (white, chosen) = (look::SUNKEN, look::SELECTION);
        let (key, body, blue) = (look::TITLE_KEY, look::SURFACE, look::ACCENT);
        let night = look::NIGHT_SURFACE;
        // What to do, and a pixel to look at after it, with its color.
        let steps = [
            // The window in front is low: the choice opens over its control.
            ("fields", Key("\x1b[C"), None),
            ("name", Key("\tx"), None),
            ("the choice", Key("\t"), None),
            ("open", Key("\r"), Some((370, 676, chosen))),
            ("down", Key("\x1b[B"), Some((370, 694, chosen))),
            ("swallowed", Key("q"), Some((370, 694, chosen))),
            ("chosen", Key("\r"), Some((370, 694, body))),
            ("open by mouse", Click(250, 744), Some((370, 694, chosen))),
            ("outside", Click(250, 600), Some((370, 694, body))),
            ("open again", Click(250, 744), Some((370, 694, chosen))),
            ("last line", Click(250, 712), Some((370, 712, white))),
            // The other, with its table.
            ("in front", Click(250, 30), None),
            ("to the table", Key("\x1b[C\x1b[C"), None),
            ("its lines", Key("\t"), Some((200, 131, chosen))),
            ("a line", Key("\x1b[B"), Some((200, 163, chosen))),
            ("the last", Key("\x1b[F"), Some((200, 285, chosen))),
            ("the wheel", Wheel(200, 180), None),
            ("sorted", Click(260, 110), Some((200, 131, chosen))),
            ("turned around", Click(260, 110), Some((200, 131, chosen))),
            ("a line clicked", Click(200, 185), Some((200, 185, chosen))),
            ("buttons", Click(90, 64), None),
            // The menu and the Dock, which stay over the windows.
            ("a menu", Click(850, 48), Some((700, 52, chosen))),
            ("the next item", Key("\x1b[B"), Some((700, 100, chosen))),
            ("another menu", Click(850, 72), Some((700, 72, chosen))),
            ("its window", Key("\r"), Some((700, 72, key))),
            ("behind the menu", Click(930, 80), None),
            ("to the front", Click(982, 105), Some((700, 72, key))),
            ("a tile", Click(982, 170), Some((700, 72, key))),
            ("closed", Key("\x1bw"), Some((700, 72, body))),
            ("from the Dock", Click(982, 105), Some((700, 72, key))),
            // A drag over a list, and the desktop: the window's contents start
            // at (601, 428), and a line is 22 high from (612, 439).
            ("held", Press(700, 463), Some((700, 463, chosen))),
            ("dragged", Move(690, 483), Some((613, 484, blue))),
            ("over the first", Move(690, 445), Some((613, 484, white))),
            ("under the last", Move(690, 560), Some((613, 484, blue))),
            ("outside", Move(500, 700), Some((613, 484, white))),
            ("over a line", Move(640, 500), Some((613, 500, blue))),
            ("dropped", Release(640, 500), Some((700, 500, chosen))),
            // Ctrl-N goes from day to night, and back.
            ("night", Key("\x0e"), Some((10, 700, night))),
            ("a line by night", Key("\x1b[A"), None),
            ("a menu by night", Click(850, 48), None),
            ("closed by night", Key("\x1b"), None),
            ("day", Key("\x0e"), Some((10, 700, body))),
        ];
        for (i, (what, step, look)) in steps.into_iter().enumerate() {
            match step {
                Key(k) => input.type_in(k.as_bytes()),
                Click(x, y) => {
                    system.push_pointer(PointerEvent::Press { x, y, button: 1 });
                    system.push_pointer(PointerEvent::Release { x, y, button: 1 });
                }
                Press(x, y) => system.push_pointer(PointerEvent::Press { x, y, button: 1 }),
                Move(x, y) => system.push_pointer(PointerEvent::Move { x, y }),
                Release(x, y) => system.push_pointer(PointerEvent::Release { x, y, button: 1 }),
                Wheel(x, y) => system.push_pointer(PointerEvent::Wheel {
                    x,
                    y,
                    direction: -1,
                }),
            }
            let mut took = settle(system)?;
            if let Some((x, y, color)) = look {
                // A new window takes longer to show than settle waits.
                let there = |s: &System<Typed, Vec<u8>>| {
                    i64::from(s.picture().pixels[(y * WIDTH_PIXELS + x) as usize].value()) == color
                };
                for _ in 0..3 {
                    if !there(system) {
                        took += settle(system)?;
                    }
                }
            }
            let alone = system.picture();
            keep(&format!("controls-{i:02}"), &alone);
            if let Some((x, y, color)) = look {
                let found = i64::from(alone.pixels[(y * WIDTH_PIXELS + x) as usize].value());
                assert_eq!(found, color, "{i}, {what}: at ({x}, {y})");
            }
            input.type_in(b"\x12");
            let all = settle_after(system, 2_000_000)?;
            assert!(system.picture().pixels == alone.pixels, "after {i}, {what}");
            assert!(all > 0, "{i}, {what}: everything was painted again");
            eprintln!("{what}: {took} instructions, all: {all}");
        }
        input.type_in(b"\x03");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// A menu in a terminal (ADR-0062): the mouse opens it, and the arrows pass
/// over the item that cannot be chosen.
#[test]
fn a_menu_in_the_terminal() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/menu.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    // Row 3, column 6 of the terminal is the first item, and row 4 the next.
    let keys = b"\x1b[<0;6;3M\x1b[<0;6;3m\x1b[B\r\x1b[<0;6;4M\x1b[<0;6;4m\x1bq";
    let (stop, output) = run_program(&program, 0, keys, |system, _| system.run(Some(LIMIT)));
    assert_eq!(stop, Stop::Exit(0), "{output}");
    for text in ["Show", "More", "First", "(Not", "Checked"] {
        assert!(output.contains(text), "{text} in {output:?}");
    }
    let first = output.find("chose").expect("an item was chosen");
    assert!(output[first..].starts_with("chose Checked"), "{output:?}");
    assert!(output[first + 13..].contains("Direct"), "{output:?}");
}

/// `workspace` (ADR-0062): the Dock opens programs, whose windows the mouse
/// drags, uses and closes; the menu does what the window in front can; and
/// Log Out leaves the screen to the shell.
#[test]
#[expect(clippy::too_many_lines, reason = "one session, step after step")]
fn the_workspace_opens_programs_and_windows() {
    use tvm::screen::{PointerEvent, pixel};
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut left = None;
    let (stop, output) = run_on(disk, 0, b"workspace\n", |system, input| {
        let at = |s: &System<Typed, Vec<u8>>, x: i64, y: i64| {
            i64::from(s.picture().pixels[(y * WIDTH_PIXELS + x) as usize].value())
        };
        while at(system, 630, 760) != look::DESKTOP {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle_desk(system)?;
        // Runs until a pixel has a color, for what another program draws.
        let until = |system: &mut System<Typed, Vec<u8>>, x, y, color| {
            let start = system.steps();
            while at(system, x, y) != color {
                assert!(system.steps() < start + LIMIT, "({x}, {y}) is not {color}");
                system.run(Some(system.steps() + 100_000))?;
            }
            settle_desk(system)
        };
        // Each of these changes the picture, however long it takes to start.
        let click = |system: &mut System<Typed, Vec<u8>>, x, y| {
            let before = system.picture();
            system.push_pointer(PointerEvent::Press { x, y, button: 1 });
            system.push_pointer(PointerEvent::Release { x, y, button: 1 });
            settle_desk_changed(system, &before)
        };
        let keys = |system: &mut System<Typed, Vec<u8>>, keys: &[u8]| {
            let before = system.picture();
            input.type_in(keys);
            settle_desk_changed(system, &before)
        };
        keep("work-0", &system.picture());
        // A click on what is behind the windows leaves them where they are.
        let before = system.picture().pixels.clone();
        system.push_pointer(PointerEvent::Press {
            x: 800,
            y: 700,
            button: 1,
        });
        system.push_pointer(PointerEvent::Release {
            x: 800,
            y: 700,
            button: 1,
        });
        settle_desk(system)?;
        assert!(
            before == system.picture().pixels,
            "a click behind the windows changed the picture"
        );
        // Files is open, and the Dock says so; the calculator is not.
        assert_eq!(
            [at(system, 958, 130), at(system, 958, 195)],
            [look::ACCENT, look::RAISED]
        );
        // It shows the root in a column, with apps selected, and apps in the
        // next. Right goes there, and Down selects a file.
        assert_eq!(
            [at(system, 300, 50), at(system, 300, 206)],
            [look::TITLE_KEY, look::SELECTION]
        );
        keys(system, b"\x1b[C")?;
        assert_eq!(
            [at(system, 300, 206), at(system, 480, 206)],
            [look::IDLE, look::SELECTION]
        );
        keys(system, b"\x1b[B")?;
        assert_eq!(at(system, 480, 228), look::SELECTION);
        keep("columns-0", &system.picture());
        // A click on a folder in the first column goes back there.
        click(system, 200, 272)?;
        assert_eq!(
            [at(system, 300, 272), at(system, 480, 228)],
            [look::SELECTION, look::SUNKEN]
        );
        keep("columns-1", &system.picture());
        // Right, then Down past the folder of preferences, and Enter shows the first
        // file of etc.
        keys(system, b"\x1b[C")?;
        keys(system, b"\x1b[B")?;
        keys(system, b"\r")?;
        keep("columns-2", &system.picture());
        assert_eq!(
            at(system, 170, 50),
            look::TITLE_IDLE,
            "the file is over Files"
        );
        keys(system, b"\x1bw")?;
        keys(system, b"\x1b[D")?;
        keys(system, b"\x1b[H")?;
        // As a table, whose first line is selected. Enter opens bin.
        keys(system, b"\x1b2")?;
        keep("columns-3", &system.picture());
        assert_eq!(
            [at(system, 300, 50), at(system, 350, 230)],
            [look::TITLE_KEY, look::SELECTION]
        );
        keys(system, b"\r")?;
        // The menu View opens at the side of the menu, and Size sorts by it.
        click(system, 60, 96)?; // View
        keep("work-1", &system.picture());
        click(system, 200, 168)?;
        keep("work-2", &system.picture());
        // A click on the same title closes its menu; one on another, too, and
        // opens that one.
        let mut before = system.picture();
        click(system, 60, 48)?;
        assert!(before.pixels != system.picture().pixels, "File opened");
        click(system, 60, 48)?;
        assert!(before.pixels == system.picture().pixels, "File closed");
        click(system, 60, 48)?;
        click(system, 60, 144)?;
        keep("work-3", &system.picture());
        // Open, then the third program: the calculator, over Files.
        keys(system, b"\x1b[B")?;
        keys(system, b"\x1b[B")?;
        keys(system, b"\r")?;
        keep("work-4", &system.picture());
        assert_eq!(at(system, 958, 260), look::ACCENT);
        let typed = keys(system, b"12*(3+0t1T)\r")?;
        eprintln!("an expression: {typed} instructions, with the wait after it");
        keep("work-4", &system.picture());
        // Its title drags it.
        let title = |x, y| PointerEvent::Move { x, y };
        system.push_pointer(PointerEvent::Press {
            x: 400,
            y: 100,
            button: 1,
        });
        settle_desk(system)?;
        for i in 1..=5 {
            system.push_pointer(title(400 + 4 * i, 100 + 40 * i));
            let took = settle_desk(system)?;
            eprintln!("a move: {took} instructions");
            assert!(took < 3_000_000, "{took}");
        }
        system.push_pointer(PointerEvent::Release {
            x: 420,
            y: 300,
            button: 1,
        });
        settle_desk(system)?;
        keep("work-5", &system.picture());
        // The Dock brings Files to the front, and back goes the calculator,
        // which Alt W closes.
        click(system, 982, 105)?;
        assert_eq!(at(system, 300, 50), look::TITLE_KEY);
        click(system, 982, 235)?;
        assert_eq!(at(system, 300, 50), look::TITLE_IDLE);
        keys(system, b"\x1bw")?;
        assert_eq!(at(system, 958, 260), look::RAISED);
        // Up to the root, where apps is selected, to etc, the fourth as folders
        // of one block have one size, and the larger file there.
        keys(system, b"\r")?;
        for key in [
            &b"\x1b[B"[..],
            b"\x1b[B",
            b"\x1b[B",
            b"\r",
            b"\x1b[F",
            b"\r",
        ] {
            keys(system, key)?;
        }
        keep("work-6", &system.picture());
        assert_eq!(
            at(system, 300, 50),
            look::TITLE_IDLE,
            "the file is over Files"
        );
        keys(system, b"\x1bw")?;
        assert_eq!(at(system, 300, 50), look::TITLE_KEY);
        // Paint is a window too (ADR-0075), with a white picture, and Alt W
        // closes it.
        before = system.picture();
        click(system, 982, 430)?;
        keep("work-7", &system.picture());
        let white = pixel(13, 13, 13);
        let shown = system.picture();
        let whites = shown
            .pixels
            .iter()
            .filter(|p| i64::from(p.value()) == white)
            .count();
        assert!(whites > 150_000, "{whites} white pixels");
        keys(system, b"\x1bw")?;
        keep("work-7b", &system.picture());
        assert!(
            before.pixels == system.picture().pixels,
            "the windows are back"
        );
        // The gallery of controls.
        click(system, 982, 365)?;
        keep("work-8", &system.picture());
        keys(system, b"\x1bw")?;
        keys(system, b"\x1bw")?;
        // No window is left: the menu is the Workspace's own.
        keep("work-9", &system.picture());
        assert_eq!(at(system, 300, 200), look::DESKTOP);
        // Log Out, and the shell has the terminal again.
        click(system, 60, 120)?;
        until(system, 300, 200, 0)?;
        left = Some(at(system, 300, 200));
        input.type_in(b"echo back\nexit\n");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(left, Some(0), "the screen is left gray");
    assert!(
        output.ends_with("echo back\nback\n/home/me $ exit\n"),
        "{output}"
    );
}

/// Windows change size by their corner, are put away in the Dock and come back, and
/// the Dock ends a program that hangs (ADR-0105).
#[test]
#[expect(clippy::too_many_lines, reason = "one session, step after step")]
fn the_dock_keeps_windows_and_ends_programs() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_on(disk, 0, b"workspace\n", |system, input| {
        let at = |s: &System<Typed, Vec<u8>>, x: i64, y: i64| {
            i64::from(s.picture().pixels[(y * WIDTH_PIXELS + x) as usize].value())
        };
        while at(system, 630, 760) != look::DESKTOP {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle_desk(system)?;
        let press = |x, y| PointerEvent::Press { x, y, button: 1 };
        let release = |x, y| PointerEvent::Release { x, y, button: 1 };
        let moved = |x, y| PointerEvent::Move { x, y };
        let mut n = 0;
        let mut send = |system: &mut System<Typed, Vec<u8>>, events: &[PointerEvent]| {
            for &event in events {
                system.push_pointer(event);
                settle_desk(system)?;
            }
            keep(&format!("away-{n}"), &system.picture());
            n += 1;
            std::io::Result::Ok(())
        };
        send(system, &[])?;
        // Terminal.
        send(system, &[press(982, 495), release(982, 495)])?;
        // Its corner makes it larger, and the shell hears of it.
        let corner = [
            press(828, 486),
            moved(860, 530),
            moved(900, 600),
            release(900, 600),
        ];
        send(system, &corner)?;
        assert_eq!(at(system, 880, 580), look::SUNKEN);
        input.type_in(b"clear; stty size | tee size\r");
        settle_desk(system)?;
        // The box beside the one that closes it puts it away: Files is in front, and
        // the Dock has a tile more, which brings it back.
        send(system, &[press(867, 77), release(867, 77)])?;
        assert_eq!(
            [at(system, 958, 587), at(system, 300, 50)],
            [look::TITLE_IDLE, look::TITLE_KEY]
        );
        send(system, &[press(982, 561), release(982, 561)])?;
        assert_eq!(
            [at(system, 982, 587), at(system, 880, 580)],
            [look::DESKTOP, look::SUNKEN]
        );
        // So does the tile of its program, after Alt M.
        input.type_in(b"\x1bm");
        settle_desk(system)?;
        send(system, &[])?;
        assert_eq!(at(system, 880, 580), look::DESKTOP);
        send(system, &[press(982, 495), release(982, 495)])?;
        // Files gets no smaller than its least size.
        let corner = [
            press(170, 300),
            release(170, 300),
            press(934, 552),
            moved(300, 200),
            release(300, 200),
        ];
        send(system, &corner)?;
        assert_eq!(
            [at(system, 630, 330), at(system, 650, 50)],
            [look::SUNKEN, look::DESKTOP]
        );
        send(system, &[press(982, 495), release(982, 495)])?;
        // Terminal stops with a menu open, which would get every press. The first
        // press shows that it does not listen, and three seconds later the others
        // have the mouse again.
        input.type_in(b"(sleep 50; kill -STOP $PPID) &\r");
        settle_desk(system)?;
        send(system, &[press(60, 72), release(60, 72)])?;
        assert_eq!(at(system, 270, 120), look::SURFACE, "its menu is open");
        system.run(Some(system.steps() + 90_000_000))?;
        send(system, &[press(700, 700), release(700, 700)])?;
        assert_eq!(at(system, 270, 120), look::SURFACE, "it stopped");
        // The other button on its tile: Show, Quit and Force Quit, which asks.
        let (x, y, button) = (982, 495, 3);
        let other = [
            PointerEvent::Press { x, y, button },
            PointerEvent::Release { x, y, button },
        ];
        send(system, &other)?;
        send(system, &[press(884, 527), release(884, 527)])?;
        assert_eq!(
            at(system, 958, 520),
            look::ACCENT,
            "it runs until the answer"
        );
        input.type_in(b"\r");
        settle_desk(system)?;
        send(system, &[])?;
        assert_eq!(
            [at(system, 958, 520), at(system, 700, 400)],
            [look::RAISED, look::DESKTOP],
            "it is gone"
        );
        assert_eq!(at(system, 300, 50), look::TITLE_KEY, "Files has the keys");
        // Log Out.
        for event in [press(60, 216), release(60, 216)] {
            system.push_pointer(event);
        }
        system.run(Some(system.steps() + 25_000_000))?;
        input.type_in(b"exit\n");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// Programs as bundles, and what the user chooses (ADR-0106): Preferences changes
/// the background and shows a clock at once, a tile leaves the Dock, a program in
/// the folder of the user starts from Files, and all of it is there the next time.
#[test]
fn preferences_and_programs_of_the_user() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let start = b"mkdir Mine.app; cp /apps/Gallery.app/Gallery Mine.app/Mine; \
echo 'opens txt' >Mine.app/Info; workspace\n";
    let (stop, output) = run_on(disk, 0, start, |system, input| {
        let at = |s: &System<Typed, Vec<u8>>, x: i64, y: i64| {
            i64::from(s.picture().pixels[(y * WIDTH_PIXELS + x) as usize].value())
        };
        while at(system, 630, 760) != look::DESKTOP {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle_desk(system)?;
        let mut n = 0;
        let mut click = |system: &mut System<Typed, Vec<u8>>, x, y, button| {
            for event in [
                PointerEvent::Press { x, y, button },
                PointerEvent::Release { x, y, button },
            ] {
                system.push_pointer(event);
            }
            settle_desk(system)?;
            keep(&format!("bundle-{n}"), &system.picture());
            n += 1;
            std::io::Result::Ok(())
        };
        click(system, 982, 40, 1)?;
        click(system, 900, 72, 1)?;
        // Some of the color of −1 in the background, and a clock.
        assert_eq!(at(system, 630, 760), look::DESKTOP);
        click(system, 375, 164, 1)?;
        let minus = at(system, 630, 760);
        assert_ne!(minus, look::DESKTOP);
        let has_time = |s: &System<Typed, Vec<u8>>| (16..80).any(|x| at(s, x, 740) != minus);
        assert!(!has_time(system));
        click(system, 468, 204, 1)?;
        assert!(has_time(system));
        // The Gallery leaves the Dock, where the next tiles move up.
        click(system, 982, 365, 3)?;
        click(system, 884, 350, 1)?;
        // Home, and the program there, which has no icon and shows that of any.
        click(system, 400, 540, 1)?;
        click(system, 205, 146, 1)?;
        click(system, 557, 206, 1)?;
        input.type_in(b"\r");
        settle_desk(system)?;
        keep("bundle-mine", &system.picture());
        assert_eq!(at(system, 958, 586), look::ACCENT, "it runs");
        // Log Out, and the same desk again.
        let leave = |system: &mut System<Typed, Vec<u8>>| {
            for (x, y) in [(982, 40), (900, 96)] {
                system.push_pointer(PointerEvent::Press { x, y, button: 1 });
                system.push_pointer(PointerEvent::Release { x, y, button: 1 });
                settle_desk(system)?;
            }
            settle_desk(system)
        };
        leave(system)?;
        input.type_in(b"cat .preferences/*; workspace\n");
        let most = system.steps() + LIMIT;
        while at(system, 630, 760) != minus {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= most {
                return Ok(stop);
            }
        }
        settle_desk(system)?;
        assert!(has_time(system));
        keep("bundle-again", &system.picture());
        leave(system)?;
        input.type_in(b"exit\n");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let kept = "background minus\nclock 24\ndock Files\ndock Edit\ndock Calculator\n\
dock Trit Inspector\ndock Paint\ndock Terminal\n";
    assert!(output.replace('\r', "").contains(kept), "{output}");
}

/// Services (ADR-0108): a filter sorts what is selected in Edit, one that fails
/// changes nothing, and a number goes to the Trit Inspector, which starts for it.
#[test]
fn services_take_what_is_selected() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_on(disk, 0, b"workspace\n", |system, input| {
        let at = |s: &System<Typed, Vec<u8>>, x: i64, y: i64| {
            i64::from(s.picture().pixels[(y * WIDTH_PIXELS + x) as usize].value())
        };
        while at(system, 630, 760) != look::DESKTOP {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle_desk(system)?;
        let mut n = 0;
        let mut step = |system: &mut System<Typed, Vec<u8>>, keys: &[u8], clicks: &[(i64, i64)]| {
            if !keys.is_empty() {
                input.type_in(keys);
                settle_desk(system)?;
            }
            for &(x, y) in clicks {
                system.push_pointer(PointerEvent::Press { x, y, button: 1 });
                system.push_pointer(PointerEvent::Release { x, y, button: 1 });
                settle_desk(system)?;
            }
            keep(&format!("service-{n}"), &system.picture());
            n += 1;
            std::io::Result::Ok(())
        };
        step(system, b"", &[(982, 170)])?;
        // Sorted, and saved under the name that Edit proposes.
        step(system, b"3 c\r1 a\r2 b\x1ba", &[(60, 120), (201, 120)])?;
        step(system, b"\x1bs", &[])?;
        step(system, b"\r", &[])?;
        // A command that fails says so, and the text stays.
        step(system, b"\x1baexit 3\x1ba", &[(60, 120), (201, 240)])?;
        step(system, b"\r", &[])?;
        step(system, b"\x1bs", &[])?;
        // The Trit Inspector starts, and has the number.
        assert_eq!(at(system, 958, 325), look::RAISED);
        step(system, b"\x1ba25\x1ba", &[(60, 120), (201, 336)])?;
        assert_eq!(at(system, 958, 325), look::ACCENT);
        // A filter leaves nothing behind.
        step(system, b"", &[(982, 40), (900, 96)])?;
        settle_desk(system)?;
        input.type_in(b"cat Untitled; ls /tmp | grep -c service; cat .edit/*.text; exit\n");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let output = output.replace('\r', "");
    assert!(output.contains("exit 3\n0\n25\n"), "{output}");
}

/// The desktop without the mouse (ADR-0109): the menu, the Dock, the next window,
/// moving one, drawing in Paint, and what a reader of the screen is told.
#[test]
fn the_desktop_by_keys() {
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::trusting_readers(disk);
    let (stop, output) = run_on(disk, 0, b"workspace\n", |system, input| {
        let at = |s: &System<Typed, Vec<u8>>, x: i64, y: i64| {
            i64::from(s.picture().pixels[(y * WIDTH_PIXELS + x) as usize].value())
        };
        while at(system, 630, 760) != look::DESKTOP {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle_desk(system)?;
        let keys: [(&str, &[u8]); 14] = [
            ("the Dock", b"\x1bl"),
            ("the system", b"\x1b[C"),
            ("back", b"\x1b[D"),
            ("a terminal", b"\x1b[A\r"),
            (
                "a reader",
                b"describe -f >said & sleep 1; describe Workspace >all\r",
            ),
            ("the Dock again", b"\x1bl"),
            ("Edit", b"\x1b[B\x1b[B\r"),
            ("the menu", b"Hello\x1bu"),
            ("its windows", b"\x1b[B\x1b[B\x1b[C\x1b[B\x1b[B"),
            ("moved", b"\r\x1b[B\x1b[B\x1b[C\x1b[1;2C\r"),
            ("saved", b"\x1bs\r"),
            ("the window behind", b"\x1bj"),
            ("the one behind that", b"\x1bj"),
            ("logged out", b"\x1bl\x1b[C\x1b[A\r"),
        ];
        for (n, (_, typed)) in keys.iter().enumerate() {
            input.type_in(typed);
            settle_desk(system)?;
            keep(&format!("keys-{n}"), &system.picture());
        }
        input.type_in(b"cat all said; exit\n");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let output = output.replace('\r', "");
    for said in [
        // What `describe` says of Files, and then what the keys went to.
        "\nmenu \"Workspace\"\n  | File, has more\n",
        "\nwindow \"/\"\n  button \"Back\", off\n",
        "  list: apps/, 1 of 8, has the keys\n    | apps/\n    | bin/\n",
        "  list \"apps/\": none of 14\n    | Calculator.app\n",
        "\nWorkspace: menu: Edit, has more, 3 of 8\n",
        "\nEdit: window \"Untitled\": changed; text area: Hello\n",
        "\nEdit: menu: Move by Keys, 3 of 5\n",
        "\nEdit: window \"Untitled\": at 124, 224, size 514 by 626; text area: Hello\n",
        "\nWorkspace: menu: Log Out, 4 of 4\n",
    ] {
        assert!(output.contains(said), "{said}\nis not in\n{output}");
    }
}

/// A program reads what the windows show only if the user lets it (ADR-0109), and the
/// question goes with the program that waits for it.
#[test]
fn a_reader_of_the_screen_asks_first() {
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let session = b"mkdir .preferences; echo 'readers any' >.preferences/Desktop\n\
        cat >all <<'END'\n\
        /apps/Edit.app/Edit & e=$!; sleep 15\n\
        describe Edit; echo no $?\n\
        describe Edit | grep window; echo yes\n\
        describe Edit & d=$!; sleep 8; ps -e | grep -c windows; kill $d; sleep 3; ps -e | grep -c windows\n\
        kill $e; wait\nEND\n\
        windows sh all >said 2>&1; cat said; exit\n";
    let (stop, output) = run_on(disk, 0, session, |system, input| {
        system.run(Some(48_000_000))?;
        // Enter alone is no, as it may have been meant for a program.
        for (n, typed) in [&b"\r"[..], b"\t\r"].iter().enumerate() {
            keep(&format!("reader-{n}"), &system.picture());
            input.type_in(typed);
            system.run(Some(system.steps() + 9_000_000))?;
        }
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    // What Edit writes to the terminal when it ends is no text.
    let output = output
        .replace('\r', "")
        .replace("\x1b[?1006l\x1b[?1000l\x1b[0m\x1b[?25h\x1b[?1049l", "");
    let said = "describe: not allowed to read the windows\nno 1\nwindow \"Untitled\"\nyes\n2\n1\n";
    assert!(output.contains(said), "{output}");
}

/// What was typed is in a draft while the window is open (ADR-0107): a program that is
/// ended by force loses seconds, and a second one leaves the draft of the first alone.
#[test]
fn a_draft_is_there_before_the_end() {
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::trusting_readers(disk);
    let session = b"echo file >note\n\
        cat >all <<'END'\n\
        E=/apps/Edit.app/Edit\n\
        show() { describe Edit | grep file; }\n\
        $E note & a=$!; sleep 40; cat $HOME/.edit/1.text\n\
        $E note & b=$!; sleep 12; kill -9 $a; sleep 2; echo second; show; kill -9 $b\n\
        $E note & c=$!; sleep 15; echo third; show; kill -9 $c; wait; ls $HOME/.edit; cat note\nEND\n\
        windows sh all >said 2>&1; cat said; exit\n";
    let (stop, output) = run_on(disk, 0, session, |system, input| {
        system.run(Some(25_000_000))?;
        input.type_in(b"New ");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let output = output.replace('\r', "");
    let from = output.find("New file\n").unwrap_or(0);
    assert!(
        output[from..].starts_with(
            "New file\nsecond\n  text area: file, has the keys\n\
             third\n  text area: New file, has the keys\n"
        ),
        "{output}"
    );
    assert!(output.contains("\n1.from\n1.text\nfile\n"), "{output}");
}

/// Monitor lists the processes, those that use the processor most first, draws how
/// much is used, and ends one (milestone M28).
#[test]
fn monitor_ends_a_process() {
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::trusting_readers(disk);
    let session = b"cat >all <<'END'\n\
        spin & s=$!\n/apps/Monitor.app/Monitor & m=$!\nwait $s; echo spin $?\n\
        sleep 9; describe Monitor; kill $m; wait\nEND\n\
        windows sh all >said; cat said; exit\n";
    let (stop, output) = run_on(disk, 0, session, |system, input| {
        // It draws every other second, so the picture never settles.
        let go = |system: &mut System<Typed, Vec<u8>>, n: u64| system.run(Some(system.steps() + n));
        go(system, 70_000_000)?;
        keep("monitor-0", &system.picture());
        // The first line, which is `spin`; End, and yes.
        for (n, typed) in [&b"\x1b[B"[..], b"\t\r", b"\r"].iter().enumerate() {
            input.type_in(typed);
            go(system, 20_000_000)?;
            keep(&format!("monitor-{}", n + 1), &system.picture());
        }
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let output = output.replace('\r', "");
    for said in [
        "\nspin 143\n",
        "\nwindow \"Monitor\"\n",
        "graph \"Processor\": ",
    ] {
        assert!(output.contains(said), "{said}\nis not in\n{output}");
    }
}

/// Tasks draw a picture on all harts while a copy goes on and the window answers: the
/// demo of milestone M29. The same input gives the same pictures, at the same step.
#[test]
fn a_picture_a_copy_and_a_desktop_on_three_harts() {
    // As much as `tos run` gives: a desktop, a copy and four stacks do not fit in RAM.
    MEMORY.set(14_348_907);
    let demo = |harts: usize| {
        HARTS.set(harts);
        let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let session = b"cat >all <<'END'\n\
            for i in 1 2 3; do cp /bin/sh copy$i; done && cmp /bin/sh copy3 && echo same &\n\
            /apps/Fractal.app/Fractal & f=$!\nwait $!; echo fractal $?\nwait\nEND\n\
            windows sh all >said; cat said; exit\n";
        let mut pictures = Vec::new();
        let (stop, output) = run_on(disk, 0, session, |system, input| {
            for (n, typed) in [&b""[..], b"\r", b"\r\r\r", b"\x1bq"].iter().enumerate() {
                input.type_in(typed);
                system.run(Some(system.steps() + 90_000_000))?;
                let picture = system.picture();
                keep(&format!("fractal-{harts}-{n}"), &picture);
                pictures.push(picture);
            }
            system.run(Some(system.steps() + LIMIT))
        });
        assert_eq!(stop, Stop::Exit(0), "{output}");
        assert!(
            output.contains("same") && output.contains("fractal 0"),
            "{output}"
        );
        assert!(pictures[0] != pictures[1] && pictures[1] != pictures[2]);
        (pictures, output)
    };
    let (first, told) = demo(3);
    let (again, told_again) = demo(3);
    assert!(first == again, "the pictures differ");
    assert_eq!(told, told_again);
}

/// Interface Builder draws a window, writes what it does, and keeps it as a program
/// that the desktop starts (ADR-0111): the demo of milestone M28.
#[test]
fn interface_builder_makes_a_program() {
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::trusting_readers(disk);
    let session = b"cat >all <<'END'\n\
\"/apps/Interface Builder.app/Interface Builder\" & sleep 170; describe 'Interface Builder' >made; kill $!; wait\n\
workspace & sleep 88; describe Fahrenheit; kill $!\nEND\n\
windows sh all >said 2>&1; cat said made Apps/Fahrenheit.app/Fahrenheit; exit\n";
    let (stop, output) = run_on(disk, 0, session, |system, input| {
        system.run(Some(20_000_000))?;
        settle_desk(system)?;
        keep("interface-0", &system.picture());
        let keys: [&[u8]; 13] = [
            // A row with a field and a button, and what they say of themselves.
            b"\rf\r\t\t\x15Celsius\tcelsius\t20",
            b"\x1b[Z\x1b[Z\x1b[Z\x1b[Zb\x1b[B\x1b[B\r",
            b"\t\t\x15Convert\t\tresult=\"$((celsius * 9 / 5 + 32)) F\"",
            // In the window itself, a text for the result, and a title.
            b"\x1b[Z\x1b[Z\x1b[Z\x1b[A\x1b[A\x1b[A\x1b[Zte\r",
            b"\t\t\x15\tResult\t\r\x1b[B\x1b[B\x1b[B\r",
            b"\x1b[Z\x1b[Z\x1b[Z\x1b[A\x1b[A\x1b[A\x1b[A\t\x15Fahrenheit",
            // Saved in the folder of the user, and closed.
            b"\x1bs",
            b"\x15Fahrenheit\r",
            // The Workspace.
            b"",
            b"\x1bu",
            b"\x1b[B\x1b[B\x1b[B\x1b[B\x1b[C\x1b[A",
            b"\r",
            b"\t\r",
        ];
        for (n, typed) in keys.iter().enumerate() {
            input.type_in(typed);
            let steps = if n == 8 { 90_000_000 } else { 13_000_000 };
            system.run(Some(system.steps() + steps))?;
            keep(&format!("interface-{}", n + 1), &system.picture());
        }
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let output = output.replace('\r', "");
    for said in [
        "\nwindow \"Fahrenheit\"\n  text: Celsius\n  text field \"Celsius\": 20\n  \
         button \"Convert\", has the keys\n  text: 68 F\n",
        "\n  drawing \"Fahrenheit\": window \"Fahrenheit\", 1 of 5\n",
        "\nexec window \"$0\" \"$@\"\n\nwindow \"Fahrenheit\"\n  row\n    \
         field \"Celsius\" name=celsius value=20\n    button \"Convert\"\n      \
         : result=\"$((celsius * 9 / 5 + 32)) F\"\n  text name=result style=large\n",
    ] {
        assert!(output.contains(said), "{said}\nis not in\n{output}");
    }
}

/// The mouse drags parts into the window and to other places in it, Undo takes them
/// back, and a command that fails says so (ADR-0111).
#[test]
fn interface_builder_by_mouse() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::trusting_readers(disk);
    let session = b"cat >all <<'END'\n\
\"/apps/Interface Builder.app/Interface Builder\" & sleep 130; describe 'Interface Builder'\nEND\n\
windows sh all >said 2>&1; cat said; exit\n";
    let (stop, output) = run_on(disk, 0, session, |system, input| {
        system.run(Some(20_000_000))?;
        settle_desk(system)?;
        let mut n = 0;
        let mut drag = |system: &mut System<Typed, Vec<u8>>, from: (i64, i64), to: (i64, i64)| {
            let (x, y) = from;
            system.push_pointer(PointerEvent::Press { x, y, button: 1 });
            system.run(Some(system.steps() + 1_000_000))?;
            for part in 1..=4 {
                let (x, y) = (x + (to.0 - x) * part / 4, y + (to.1 - y) * part / 4);
                system.push_pointer(PointerEvent::Move { x, y });
                system.run(Some(system.steps() + 1_000_000))?;
            }
            keep(&format!("parts-{n}"), &system.picture());
            n += 1;
            let (x, y) = to;
            system.push_pointer(PointerEvent::Release { x, y, button: 1 });
            system.run(Some(system.steps() + 5_000_000))
        };
        // A text, a button under it, and that dragged over it.
        drag(system, (195, 163), (353, 153))?;
        drag(system, (195, 186), (353, 200))?;
        drag(system, (315, 188), (315, 148))?;
        // A row, taken back.
        drag(system, (195, 97), (353, 230))?;
        input.type_in(b"\x1bz");
        system.run(Some(system.steps() + 5_000_000))?;
        // The button gets commands that fail, and is tried.
        input.type_in(b"\t\t\t\techo not today >&2; false\x1bt");
        system.run(Some(system.steps() + 40_000_000))?;
        input.type_in(b"\r");
        system.run(Some(system.steps() + 10_000_000))?;
        keep("parts-4", &system.picture());
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let output = output.replace('\r', "");
    for said in [
        "  text: not today\n  button \"Go On\"",
        "\nwindow \"Untitled\"\n  button \"Button\", has the keys\n  text: Text\n",
        "\n  drawing \"Untitled\": button \"Button\", 2 of 3\n    button \"Button\"\n    text: Text\n",
    ] {
        assert!(output.contains(said), "{said}\nis not in\n{output}");
    }
}

/// A window that a file describes: its commands when it opens, the items of a list, trits
/// that follow each other, and commands that fail (ADR-0111, and the tutorial).
#[test]
fn a_file_is_a_window() {
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::trusting_readers(disk);
    let session = b"mkdir -p Apps/Sign.app; cat >Apps/Sign.app/Sign <<'END'\n\
exec window \"$0\" \"$@\"\n\nwindow \"Sign\"\n  : lines_items=$(ls /apps | head -n 2); pwd >place\n  \
trits \"Number\" name=n value=6 count=5\n    : other=$((-n))\n  \
trits \"Turned\" name=other value=-6 count=5\n  list name=lines lines=3\n  \
field \"Celsius\" name=celsius value=cold\n    : result=\"$((celsius * 9 / 5 + 32)) F\"\n  \
text name=result\nEND\n\
chmod 755 Apps/Sign.app/Sign; cat >all <<'END'\n\
Apps/Sign.app/Sign & sleep 60; describe Sign; cat Apps/Sign.app/place\nEND\n\
windows sh all >said 2>&1; cat said; window all; echo $?; exit\n";
    let (stop, output) = run_on(disk, 0, session, |system, input| {
        system.run(Some(36_000_000))?;
        input.type_in(b"+");
        system.run(Some(system.steps() + 6_000_000))?;
        keep("sign-0", &system.picture());
        system.run(Some(system.steps() + 10_000_000))?;
        input.type_in(b"\t\t\t\r");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let output = output.replace('\r', "");
    let said = "\nwindow \"Sign\": Celsius: 1: arithmetic: 'cold' is not a number\n  \
         text: Celsius: 1: arithmetic: 'cold' is not a number\n  button \"Go On\", has the keys\n\
         menu \"Sign\"\n  | Windows, has more\n  | Quit, Alt Q\n\
         window \"Sign\"\n  text: Number\n  trits \"Number\": 001T1, at t0\n  \
         text: Turned\n  trits \"Turned\": 00T1T, at t0\n  \
         list: none of 2\n    | Calculator.app\n    | Edit.app\n  \
         text: Celsius\n  text field \"Celsius\": cold, has the keys\n\
         /home/me/Apps/Sign.app\n";
    assert!(output.contains(said), "{output}");
    assert!(
        output.contains("\nwindow: there is no window in it\n1\n"),
        "{output}"
    );
}

/// Every document of the system disk can be read and laid out, and a link to a
/// heading finds it, also in the longest ones (milestone M28).
#[test]
fn every_document_can_be_read() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/reading.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut fs = disk_with(&program, 3000, 400);
    tos::add_documents(&mut fs).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_on(fs.image().unwrap(), 0, b"", |system, _| {
        system.run(Some(20 * LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output, "read\n0 empty\nlinks\n");
}

/// Librarian shows the documents, follows a link and goes back, finds words, and
/// looks up what another program gives it (milestone M28).
#[test]
fn librarian_finds_what_is_written() {
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::trusting_readers(disk);
    let session = b"cat >all <<'END'\n\
        /apps/Librarian.app/Librarian & sleep 250; describe Librarian; kill $!; wait\nEND\n\
        windows sh all >said 2>&1; cat said; exit\n";
    let (stop, output) = run_on(disk, 0, session, |system, input| {
        // Until the window is there.
        while system.picture().pixels[300 * WIDTH_PIXELS as usize + 600].value() != 9841 {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle_desk(system)?;
        keep("librarian-0", &system.picture());
        let keys: [&[u8]; 7] = [
            // The third link, and what it leads to.
            b"\x1b[C\x1b[C\x1b[C",
            b"\r",
            b"\x1b[6~\x1b[6~",
            b"\x1bb",
            b"\x1bfregister file\r",
            b"\t\t\t\t\x1b[B",
            b"\x1bg",
        ];
        for (n, typed) in keys.iter().enumerate() {
            let before = system.picture();
            input.type_in(typed);
            settle_desk_changed(system, &before)?;
            keep(&format!("librarian-{}", n + 1), &system.picture());
        }
        system.run(Some(system.steps() + 3 * LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let output = output.replace('\r', "");
    for said in [
        "\nwindow \"System Overview\"\n",
        "  choice \"Section\": Learn, 2 of 7\n  list \"Documents\": System Overview, 1 of 1\n",
        "  page \"Document\": What TISA shares with RISC\n",
        "    | A large register file | 27 general-purpose registers, with r0 hardwired to zero (§2.1)\n",
        "  text: 1 document has \"register file\"\n",
    ] {
        assert!(output.contains(said), "{said}\nis not in\n{output}");
    }
}

/// Librarian shows pages of HTML from `httpd`, follows their links, goes back, and
/// says what it cannot show (milestone M30).
#[test]
fn librarian_reads_pages_of_other_machines() {
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::trusting_readers(disk);
    let html = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/posix/page.html"))
        .expect("the page");
    let mut session = b"mkdir w w/d; cat >w/index.html <<'END'\n".to_vec();
    session.extend(html);
    session.extend(
        b"END\necho '# Deep' >w/d/deep.md; printf 'one\\n  two\\n' >w/d/plain; echo x >w/d/x.bin\n\
          httpd -p 8000 w >log &\n\
          cat >all <<'END'\n\
          show() { describe Librarian | grep -v '^  list\\|^  *|.*, Alt\\|^    | [TA1-9CGRS]'; }\n\
          L='/apps/Librarian.app/Librarian'\n\
          $L http://localhost:8000/ & sleep 120; echo '== keys'; show; kill $!; wait\n\
          for a in d d/deep.md d/plain d/x.bin nothing; do\n\
          $L http://localhost:8000/$a & sleep 100; echo \"== $a\"; show; kill $!; wait\ndone\nEND\n\
          windows sh all >said 2>&1; cat said log; kill %1; exit\n",
    );
    let (stop, output) = run_on(disk, 0, &session, |system, input| {
        while system.picture().pixels[300 * WIDTH_PIXELS as usize + 600].value() != 9841 {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        // The page is there; its first link; and back.
        settle_desk(system)?;
        for typed in [b"\x1b[C\r", b"\x1bb"] as [&[u8]; 2] {
            let before = system.picture();
            input.type_in(typed);
            settle_desk_changed(system, &before)?;
            // The page may come after what says that it was asked for.
            system.run(Some(system.steps() + 3_000_000))?;
            settle_desk(system)?;
            keep("librarian-page", &system.picture());
        }
        system.run(Some(system.steps() + 12 * LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0));
    let output = output.replace('\r', "");
    let from = output.find("== keys\n").unwrap_or(0);
    assert_eq!(&output[from..], include_str!("posix/librarian-pages.out"));
}

/// Whatever the programs show for the keys has a name for a reader of the screen
/// (ADR-0109), unless there is only one of its kind and what it holds says it.
#[test]
fn every_control_has_a_name() {
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::trusting_readers(disk);
    // The server has the keyboard, so the programs come from a script.
    let session = b"cat >all <<'END'\n\
        for a in Calculator Gallery Librarian 'Logic Lab' Monitor Paint Preferences 'TISA Explorer' 'Trit Inspector' Users; do\n\
        \"/apps/$a.app/$a\" & sleep 25; describe \"$a\"; kill $!; wait\ndone >said\nEND\n\
        windows sh all; cat said; exit\n";
    let (stop, output) = run_on(disk, 0, session, |system, _| system.run(Some(4 * LIMIT)));
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let output = output.replace('\r', "");
    assert_eq!(output.matches("\nwindow \"").count(), 10, "{output}");
    let kinds = [
        "button",
        "check box",
        "text field",
        "choice",
        "control",
        "trits",
        "tabs",
    ];
    for line in output.lines() {
        let line = line.trim_start();
        let nameless = kinds.iter().any(|k| {
            line.strip_prefix(k)
                .is_some_and(|rest| !rest.starts_with(" \""))
        });
        assert!(!nameless, "{line}\nhas no name in\n{output}");
    }
}

/// TISA Explorer and Logic Lab (ADR-0122): what they show at first, and after what
/// a user does to a program and to a circuit.
#[test]
fn the_labs_show_what_they_do() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::trusting_readers(disk);
    let session = b"cat >all <<'END'\n\
        show() { describe \"$1\" | grep -v '^  text: [a-z0-9]* = 0$'; }\n\
        for a in 'TISA Explorer' 'Logic Lab'; do\n\
        \"/apps/$a.app/$a\" & sleep 25; show \"$a\"; sleep 70; show \"$a\"; kill $!; wait\ndone\nEND\n\
        windows sh all >said; cat said; exit\n";
    let (stop, output) = run_on(disk, 0, session, |system, input| {
        let press = |system: &mut System<Typed, Vec<u8>>, from: (i64, i64), to: (i64, i64)| {
            let ((x, y), button) = (from, 1);
            system.push_pointer(PointerEvent::Press { x, y, button });
            settle_after(system, 2_000_000)?;
            let (x, y) = to;
            system.push_pointer(PointerEvent::Move { x, y });
            system.push_pointer(PointerEvent::Release { x, y, button });
            settle_after(system, 6_000_000)
        };
        let click = |system: &mut System<Typed, Vec<u8>>, at| press(system, at, at);
        // The program runs, and one trit makes its last addition a subtraction.
        system.run(Some(45_000_000))?;
        keep("labs-explorer", &system.picture());
        click(system, (690, 303))?; // Run
        keep("labs-ran", &system.picture());
        click(system, (240, 142))?; // ADD a1, a1, a0
        click(system, (903, 405))?; // its t0
        keep("labs-trit", &system.picture());
        click(system, (240, 97))?;
        click(system, (500, 343))?;
        input.type_in(b"\x1b[F\x7f\x7f4x");
        settle_after(system, 6_000_000)?;
        keep("labs-typed", &system.picture());
        system.run(Some(155_000_000))?;
        keep("labs-lab", &system.picture());
        // x and y are 1; and g5 takes from x in place of g2.
        click(system, (244, 148))?;
        click(system, (244, 231))?;
        press(system, (244, 148), (640, 220))?;
        keep("labs-joined", &system.picture());
        system.run(Some(system.steps() + 2 * LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let output = output.replace('\r', "");
    let from = output.find("menu \"").unwrap_or(0);
    assert_eq!(&output[from..], include_str!("posix/labs.out"));
}

/// The window Users (ADR-0125): `me` chooses the first password of `root`, makes a user
/// and a group, and removes one.
#[test]
fn users_come_and_go() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::trusting_readers(disk);
    let session = b"cat >all <<'END'\n\
        /apps/Users.app/Users & sleep 900; describe Users; kill $!\nEND\n\
        windows sh all >said; cat said; id ana; ls -l /home; exit\n";
    let (stop, output) = run_on(disk, 0, session, |system, input| {
        system.run(Some(45_000_000))?;
        keep("users-0", &system.picture());
        let mut step = 0;
        let mut act = |system: &mut System<Typed, Vec<u8>>, at: (i64, i64), keys: &str| {
            step += 1;
            let ((x, y), button) = (at, 1);
            system.push_pointer(PointerEvent::Press { x, y, button });
            system.push_pointer(PointerEvent::Release { x, y, button });
            settle_after(system, 4_000_000)?;
            keep(&format!("users-{step}"), &system.picture());
            // A password is not looked at before it is all there; `crypt` takes time.
            for line in keys.split_inclusive('\r') {
                input.type_in(line.as_bytes());
                settle_after(
                    system,
                    if line.ends_with('\r') {
                        45_000_000
                    } else {
                        2_000_000
                    },
                )?;
            }
            std::io::Result::Ok(())
        };
        let (users, groups, new) = ((207, 99), (271, 99), (410, 341));
        let (remove, password, save) = ((480, 341), (565, 341), (658, 341));
        let field = |n: i64| (568, 139 + 32 * n);
        act(system, groups, "")?;
        act(system, new, "")?;
        act(system, field(0), "lab")?;
        // The first who asks chooses the password of root.
        act(system, save, "secret\rsecret\r")?;
        act(system, users, "")?;
        act(system, new, "")?;
        act(system, field(0), "ana")?;
        act(system, field(1), "Ana")?;
        act(system, field(4), "lab")?;
        act(system, save, "")?;
        act(system, (0, 700), "first\rfirst\r")?;
        act(system, (663, 377), "")?; // Lock
        act(system, (270, 187), "")?; // me
        act(system, password, "mine\rmine\r")?;
        act(system, new, "")?;
        act(system, field(0), "bia")?;
        act(system, save, "wrong\r")?;
        act(system, save, "secret\r")?;
        act(system, (0, 700), "\x1b")?;
        act(system, remove, "")?;
        act(system, (554, 419), "secret\r")?; // Remove All
        act(system, (0, 700), "")?;
        system.run(Some(system.steps() + 2 * LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    // The server leaves the terminal as it was.
    let output = output
        .replace('\r', "")
        .replace("\x1b[?1006l\x1b[?1000l\x1b[0m\x1b[?25h\x1b[?1049l", "");
    let from = output.find("menu \"").unwrap_or(0);
    assert_eq!(&output[from..], include_str!("posix/users.out"));
}

/// The login screen (ADR-0125): a wrong password, a user without one, whose session is
/// the workspace, and the machine that a button stops.
#[test]
fn a_window_asks_who_is_there() {
    use tvm::screen::PointerEvent;
    let mut disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    tos::replace_text(
        &mut disk,
        "console::last:/bin/login -a\n",
        "console::last:/bin/login -w\n",
    );
    let (stop, output) = run_on(disk.clone(), 0, b"", |system, input| {
        system.run(Some(45_000_000))?;
        let asks = system.picture();
        keep("login-0", &asks);
        // Quit is not a way around it.
        input.type_in(b"\x1bq");
        settle_after(system, 30_000_000)?;
        assert_eq!(system.picture(), asks);
        for (i, keys) in ["root\tx", "\r", "\x15\x1b[Z\x15me\r"].iter().enumerate() {
            input.type_in(keys.as_bytes());
            settle_after(system, 60_000_000)?;
            keep(&format!("login-{}", i + 1), &system.picture());
        }
        // The workspace has more white than the login screen.
        let white =
            |p: &tvm::screen::Picture| p.pixels.iter().filter(|p| p.value() == 9841).count();
        assert!(white(&system.picture()) > 4 * white(&asks));
        input.type_in(b"\x03");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let (stop, output) = run_on(disk, 0, b"", |system, _| {
        system.run(Some(45_000_000))?;
        let (x, y, button) = (401, 471, 1); // Shut Down
        system.push_pointer(PointerEvent::Press { x, y, button });
        system.push_pointer(PointerEvent::Release { x, y, button });
        system.run(Some(system.steps() + 2 * LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// Tutorial 6, over three starts of one disk: what `me` does to share the machine,
/// what a new session may do, and two people who come in at the login screen.
#[test]
fn two_people_share_a_machine() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    // Each line is typed when what is before it has ended: a password asks anew.
    let talk = |disk, lines: &[&str]| {
        run_keeping(disk, 0, b"", |system, input| {
            for line in lines {
                system.run(Some(system.steps() + 12_000_000))?;
                input.type_in(line.as_bytes());
                input.type_in(b"\n");
            }
            system.run(Some(system.steps() + LIMIT))
        })
    };
    let (stop, first, disk) = talk(
        disk,
        &[
            "su",
            "secret",
            "secret",
            "useradd -c 'Ana' ana",
            "passwd ana",
            "hers",
            "hers",
            "groupadd lab",
            "usermod -a -G lab ana",
            "usermod -a -G lab me",
            "exit",
            "ls /home/ana",
            "cat /etc/shadow",
            "su ana",
            "hers",
            "echo 'for me only' > ~/secret",
            "id",
            "exit",
            "su -c 'mkdir /home/lab && chown :lab /home/lab && chmod 2770 /home/lab'",
            "secret",
            "exit",
        ],
    );
    assert_eq!(stop, Stop::Exit(0), "{first}");
    let (stop, second, disk) = talk(
        disk,
        &[
            "echo hello > /home/lab/note; ls -l /home/lab; ls -ld /home/lab",
            "su",
            "secret",
            "sed 's,last:/bin/login -a,respawn:/bin/login -w,' /etc/inittab > /tmp/t",
            "cat /tmp/t > /etc/inittab; tail -n 1 /etc/inittab; exit",
            "exit",
        ],
    );
    assert_eq!(stop, Stop::Exit(0), "{second}");
    let output = (first + "=== the next day\n" + &second).replace('\r', "");
    assert_eq!(output, include_str!("posix/two_people.out"));

    let (stop, output, _) = run_keeping(disk, 0, b"", |system, input| {
        let white = |s: &System<Typed, Vec<u8>>| {
            let picture = s.picture();
            picture.pixels.iter().filter(|p| p.value() == 9841).count()
        };
        system.run(Some(45_000_000))?;
        let asks = white(system);
        for (i, who) in ["me\r", "ana\thers\r"].iter().enumerate() {
            input.type_in(who.as_bytes());
            settle_after(system, 60_000_000)?;
            keep(&format!("shared-{i}-in"), &system.picture());
            assert!(white(system) > 4 * asks, "{who:?} has a workspace");
            input.type_in(b"\x03"); // logs out
            settle_after(system, 60_000_000)?;
            keep(&format!("shared-{i}-out"), &system.picture());
            assert_eq!(white(system), asks, "the login screen is back");
        }
        let (x, y, button) = (401, 471, 1); // Shut Down
        system.push_pointer(PointerEvent::Press { x, y, button });
        system.push_pointer(PointerEvent::Release { x, y, button });
        system.run(Some(system.steps() + 2 * LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// What goes from one program to another (ADR-0100): a file that the mouse drags
/// from Files to a tile of the Dock, and to a shell in Terminal, and a text that
/// Edit copies and the shell gets.
#[test]
fn programs_give_things_to_each_other() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::without_password(disk);
    let start = b"su -c \"echo it\\'s here >\\\"/it's\\\"; workspace\"\n";
    let (stop, output, disk) = run_keeping(disk, 0, start, |system, input| {
        let at = |s: &System<Typed, Vec<u8>>, x: i64, y: i64| {
            i64::from(s.picture().pixels[(y * WIDTH_PIXELS + x) as usize].value())
        };
        while at(system, 630, 760) != look::DESKTOP {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle_desk(system)?;
        let press = |x, y| PointerEvent::Press { x, y, button: 1 };
        let release = |x, y| PointerEvent::Release { x, y, button: 1 };
        let moved = |x, y| PointerEvent::Move { x, y };
        let mut n = 0;
        let mut show = |system: &System<Typed, Vec<u8>>| {
            keep(&format!("give-{n}"), &system.picture());
            n += 1;
        };
        show(system);
        // The file goes over the desk to the tile of Edit, which is outlined.
        for event in [press(211, 381), moved(600, 300), moved(982, 170)] {
            system.push_pointer(event);
            settle_desk(system)?;
        }
        show(system);
        assert_eq!(at(system, 982, 137), look::ACCENT);
        system.push_pointer(release(982, 170));
        settle_desk(system)?;
        show(system);
        // Edit copies it all and ends, and a shell still gets that.
        input.type_in(b"\x1ba\x1bc");
        settle_desk(system)?;
        input.type_in(b"\x1bw");
        settle_desk(system)?;
        for event in [press(982, 495), release(982, 495)] {
            system.push_pointer(event);
        }
        settle_desk(system)?;
        input.type_in(b"cat >/got\r");
        settle_desk(system)?;
        input.type_in(b"\x1bv\x04");
        settle_desk(system)?;
        input.type_in(b"cat ");
        settle_desk(system)?;
        show(system);
        // Terminal goes down, for the line of the file to show, and gets that too.
        for event in [
            press(500, 100),
            moved(500, 300),
            moved(500, 400),
            release(500, 400),
        ] {
            system.push_pointer(event);
            settle_desk(system)?;
        }
        show(system);
        for event in [press(211, 381), moved(400, 500), moved(500, 650)] {
            system.push_pointer(event);
            settle_desk(system)?;
        }
        show(system);
        for event in [release(500, 650), press(500, 650), release(500, 650)] {
            system.push_pointer(event);
            settle_desk(system)?;
        }
        input.type_in(b">>/got\r");
        settle_desk(system)?;
        show(system);
        // Log Out.
        for (x, y) in [(982, 40), (900, 96)] {
            system.push_pointer(press(x, y));
            system.push_pointer(release(x, y));
            system.run(Some(system.steps() + 25_000_000))?;
        }
        input.type_in(b"ls /tmp\nexit\n");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let got = tos::mkfs::read(&disk, "/got").expect("what the shell got");
    assert_eq!(String::from_utf8_lossy(&got), "it's hereit's here\n");
    // The socket and the pasteboard are gone.
    assert!(output.ends_with("ls /tmp\n/home/me $ exit\n"), "{output}");
}

/// Files move between folders with the mouse (ADR-0062): the folder under it
/// is outlined, Escape gives the drag up, and the shell finds the file where
/// it was dropped.
#[test]
fn the_mouse_moves_files_between_folders() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::without_password(disk);
    let start = b"su -c 'mkdir /a /aa; echo hello > /a/f; workspace'\n";
    let (stop, output) = run_on(disk, 0, start, |system, input| {
        let at = |s: &System<Typed, Vec<u8>>, x: i64, y: i64| {
            i64::from(s.picture().pixels[(y * WIDTH_PIXELS + x) as usize].value())
        };
        while at(system, 630, 760) != look::DESKTOP {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle_desk(system)?;
        let send = |system: &mut System<Typed, Vec<u8>>, event| {
            let before = system.picture();
            system.push_pointer(event);
            settle_desk_changed(system, &before)
        };
        let press = |x, y| PointerEvent::Press { x, y, button: 1 };
        let release = |x, y| PointerEvent::Release { x, y, button: 1 };
        let drag = |x, y| PointerEvent::Move { x, y };
        keep("drag-start", &system.picture());
        // The root, with a selected, and f in the next column. A press selects
        // f, and a move takes it over aa, which is outlined.
        send(system, press(420, 206))?;
        send(system, drag(300, 194))?;
        let took = send(system, drag(200, 228))?;
        eprintln!("a move of a file: {took} instructions, with the wait after it");
        keep("drag-0", &system.picture());
        assert_eq!(
            [at(system, 177, 228), at(system, 177, 250)],
            [look::ACCENT, look::SUNKEN]
        );
        // Over a, where it is, nothing is outlined; and Escape gives it up.
        send(system, drag(200, 206))?;
        assert_eq!(
            [at(system, 177, 206), at(system, 177, 228)],
            [look::IDLE, look::SUNKEN]
        );
        let before = system.picture();
        input.type_in(b"\x1b");
        settle_desk_changed(system, &before)?;
        system.push_pointer(release(200, 228));
        settle_desk(system)?;
        keep("drag-1", &system.picture());
        // Again, and dropped there. The second column is left empty. f is still
        // selected, so this press changes nothing.
        system.push_pointer(press(420, 206));
        settle_desk(system)?;
        send(system, drag(200, 228))?;
        send(system, release(200, 228))?;
        keep("drag-2", &system.picture());
        assert_eq!(at(system, 177, 228), look::SUNKEN);
        // One more window of folders, over the first, makes a folder in the
        // root; and the first shows it, as the last line.
        send(system, press(60, 144))?;
        send(system, press(200, 144))?;
        let before = system.picture();
        input.type_in(b"\x1bnw\r");
        settle_desk_changed(system, &before)?;
        send(system, press(168, 50))?;
        system.push_pointer(release(168, 50));
        settle_desk(system)?;
        keep("drag-3", &system.picture());
        let line = |s: &System<Typed, Vec<u8>>, y| (205..225).any(|x| at(s, x, y) != look::SUNKEN);
        assert!(
            line(system, 426) && !line(system, 448),
            "w is in the first window"
        );
        // Log Out.
        for event in [press(60, 216), release(60, 216)] {
            system.push_pointer(event);
        }
        system.run(Some(system.steps() + 25_000_000))?;
        input.type_in(b"ls /a\ncat /aa/f\nexit\n");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert!(
        output.ends_with("/home/me $ ls /a\n/home/me $ cat /aa/f\nhello\n/home/me $ exit\n"),
        "{output}"
    );
}

/// A window described by what it shows (ADR-0066): keys and clicks change the
/// state, the views that stay keep the focus and what was typed, and each
/// picture is the one that painting everything leaves.
#[test]
fn a_scene_keeps_its_views() {
    use tvm::screen::PointerEvent;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/scene.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, input| {
        while i64::from(system.picture().pixels[0].value()) != look::SURFACE {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        keep("scene", &system.picture());
        // More has the keys, as Less cannot be used yet. Then the name, whose
        // Return shows one more line over it; the trits; the box; the choice;
        // and the list, where letters find. Ctrl-N goes to the night.
        let keys = [
            "\r", "\r", "\t", "A", "d", "a", "\r", "!", "\t", "+", "\x1b[D", " ", "\t", " ", "\t",
            "\x1b[C", "\t", "th", "\r", "\x1b[F", "\x0e", "\x1b[Z",
        ];
        for (i, key) in keys.into_iter().enumerate() {
            input.type_in(key.as_bytes());
            let took = settle(system)?;
            let alone = system.picture();
            keep(&format!("scene-{i:02}"), &alone);
            repaint(system, input)?;
            assert!(system.picture() == alone, "after {i}, {key:?}");
            eprintln!("{key:?}: {took} instructions");
            assert!(took < 3_000_000, "{took}");
        }
        for event in [
            PointerEvent::Press {
                x: 90,
                y: 195,
                button: 1,
            },
            PointerEvent::Release {
                x: 90,
                y: 195,
                button: 1,
            },
        ] {
            system.push_pointer(event);
            settle(system)?;
        }
        keep("scene-last", &system.picture());
        input.type_in(b"\x03");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    // Two changes at once ask for the body once: there is one at first, and one
    // for each of the 11 keys that changed the state. The name came from the
    // field, and a click on Less counted down.
    assert_eq!(
        output,
        "count 1, bodies 1\ncount 2, bodies 2\nopened three for Ada!\ncount 1, bodies 12\n"
    );
}

/// What a test does to a window.
enum Do {
    Key(&'static str),
    Click(i64, i64),
    Drag((i64, i64), (i64, i64)),
}

/// Does each of `steps`, with its name, and checks that it leaves the picture
/// that painting everything again, as Ctrl-R does, leaves.
fn check_steps(
    name: &str,
    system: &mut System<Typed, Vec<u8>>,
    input: &Typed,
    steps: &[(&str, Do)],
) -> std::io::Result<()> {
    use tvm::screen::PointerEvent;
    for (i, (what, step)) in steps.iter().enumerate() {
        let before = system.picture();
        match *step {
            Do::Key(keys) => input.type_in(keys.as_bytes()),
            Do::Click(x, y) => {
                system.push_pointer(PointerEvent::Press { x, y, button: 1 });
                system.push_pointer(PointerEvent::Release { x, y, button: 1 });
            }
            Do::Drag((x, y), (to_x, to_y)) => {
                system.push_pointer(PointerEvent::Press { x, y, button: 1 });
                settle(system)?;
                system.push_pointer(PointerEvent::Move {
                    x: x + 20,
                    y: y - 10,
                });
                settle(system)?;
                system.push_pointer(PointerEvent::Move { x: to_x, y: to_y });
                settle(system)?;
                keep(&format!("{name}-{i:02}-drag"), &system.picture());
                system.push_pointer(PointerEvent::Release {
                    x: to_x,
                    y: to_y,
                    button: 1,
                });
            }
        }
        settle_changed(system, &before)?;
        // What writes to the disk shows in parts.
        system.run(Some(system.steps() + 5_000_000))?;
        let alone = system.picture();
        keep(&format!("{name}-{i:02}"), &alone);
        repaint(system, input)?;
        let all = system.picture();
        if all != alone {
            keep(&format!("{name}-{i:02}-all"), &all);
            panic!("after {i}, {what}");
        }
    }
    Ok(())
}

/// Files on the screen (ADR-0069): its toolbar, its shelf, the name in the
/// Inspector and the line that says what happened. Each key and click leaves the
/// picture that painting everything leaves.
#[test]
fn files_on_the_screen() {
    use Do::{Click, Drag, Key};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/browser.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, input| {
        while i64::from(system.picture().pixels[0].value()) != look::SURFACE {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        keep("files", &system.picture());
        let steps = [
            ("motd", Key("mo")),
            ("a new name", Key("\x1br\x15hello\r")),
            ("the button Undo", Click(291, 533)),
            ("search", Key("\x1bft")),
            ("found", Key("\r")),
            ("no search", Key("\x1b")),
            ("the Table", Click(294, 91)),
            ("by size", Key("\x1b4")),
            ("columns", Click(224, 91)),
            ("a new folder", Key("\x1bnnew\r")),
            ("on the shelf", Key("\x1bk")),
            ("dropped on the shelf", Drag((330, 294), (500, 140))),
            ("dropped in the Bin", Drag((330, 272), (370, 140))),
            ("the Bin", Click(370, 140)),
            ("back", Click(126, 91)),
            ("forward", Click(162, 91)),
            ("put back", Key("\x1bp")),
            ("without the Inspector", Click(854, 91)),
            ("by night", Key("\x0e")),
            ("with it", Key("\x1bi")),
            ("home", Click(144, 140)),
        ];
        check_steps("files", system, input, &steps)?;
        // An empty folder has nothing selected: no field with a name.
        let at = (207 * WIDTH_PIXELS + 800) as usize;
        assert_ne!(
            i64::from(system.picture().pixels[at].value()),
            look::NIGHT_SUNKEN
        );
        input.type_in(b"\x03");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// Edit on the screen (ADR-0070): typing, selecting with the keys and the mouse,
/// finding, undoing, and the choice between a file and what was kept of it.
#[test]
fn edit_on_the_screen() {
    use Do::{Click, Drag, Key};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/editor.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, input| {
        while i64::from(system.picture().pixels[0].value()) != look::SURFACE {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        keep("edit", &system.picture());
        let steps = [
            ("typed", Key("Really. ")),
            ("a new line", Key("\r")),
            ("undone", Key("\x1bz")),
            ("selected by keys", Key("\x1b[1;2C\x1b[1;2C\x1b[1;2B")),
            ("selected by dragging", Drag((300, 110), (420, 160))),
            ("cut", Key("\x1bx")),
            ("pasted", Key("\x1bv")),
            ("a click", Click(250, 180)),
            ("erased", Key("\x7f\x7f")),
            ("a page down", Key("\x1b[6~\x1b[6~")),
            ("the find bar", Key("\x1bfLine 7")),
            ("found", Key("\r")),
            ("by night", Key("\x0e")),
            ("the bar closed", Key("\x1b")),
            ("saved", Key("\x1bs")),
            ("changed again", Key("x")),
            ("all selected", Key("\x1ba")),
            ("a file and its draft", Key("\x0f")),
            ("the file", Key("\x1br")),
            ("the draft back", Key("\x1bz")),
            ("closed", Key("\x1bw")),
            ("by day", Key("\x0e")),
        ];
        check_steps("edit", system, input, &steps)?;
        input.type_in(b"\x03");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// The Calculator and the Trit Inspector on the screen (ADR-0066): each key and
/// click changes what it should, within the limit, and leaves the picture that
/// painting everything leaves.
#[test]
fn the_calculator_and_the_trits() {
    use tvm::screen::PointerEvent;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/apps.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, input| {
        while i64::from(system.picture().pixels[0].value()) != look::SURFACE {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        keep("apps", &system.picture());
        let check = |system: &mut System<Typed, Vec<u8>>, name: String, took: u64| {
            let alone = system.picture();
            keep(&name, &alone);
            repaint(system, input)?;
            keep(&format!("{name}-all"), &system.picture());
            assert!(system.picture() == alone, "after {name}");
            eprintln!("{name}: {took} instructions");
            Ok::<(), std::io::Error>(())
        };
        // What it takes, also before it starts to draw.
        let act = |system: &mut System<Typed, Vec<u8>>, what: &dyn Fn(&mut System<_, _>)| {
            let before = system.picture();
            what(system);
            Ok::<u64, std::io::Error>(settle_changed(system, &before)? - 1_000_000)
        };
        let keys = [
            "1", "2", "*", "4", "\r", "+", "1", "\r", "\x1b2", "\x0e", "\x14", "\x1b[Z", "\x0e",
        ];
        for (i, key) in keys.into_iter().enumerate() {
            let took = act(system, &|_| input.type_in(key.as_bytes()))?;
            check(system, format!("apps-{i:02}"), took)?;
            // Ctrl-N and Ctrl-T are for the whole screen, and paint most of it.
            assert!(
                took < 1_000_000 || matches!(key, "\x0e" | "\x14"),
                "{key:?}: {took}"
            );
        }
        for (i, (x, y)) in [(500, 263), (760, 263)].into_iter().enumerate() {
            let took = act(system, &|system| {
                system.push_pointer(PointerEvent::Press { x, y, button: 1 });
                system.push_pointer(PointerEvent::Release { x, y, button: 1 });
            })?;
            check(system, format!("apps-click-{i}"), took)?;
            // The first took 980 000 until M28e, and takes 1 120 000: 40 000 of them
            // ask whether the menu still says what can be done.
            assert!(took < 1_150_000, "a click: {took}");
        }
        input.type_in(b"\x03");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// A session of `tos run --display` ends with Log Out, and the machine with it
/// (ADR-0067).
#[test]
fn log_out_stops_the_machine() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let session = tos::WORKSPACE_SESSION.as_bytes();
    let (stop, output) = run_on(disk, 0, session, |system, _| {
        let at = (760 * WIDTH_PIXELS + 630) as usize;
        while i64::from(system.picture().pixels[at].value()) != look::DESKTOP {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle(system)?;
        for (x, y) in [(982, 40), (900, 96)] {
            system.push_pointer(PointerEvent::Press { x, y, button: 1 });
            system.push_pointer(PointerEvent::Release { x, y, button: 1 });
            if system.run(Some(system.steps() + 3_000_000))? != Stop::StepLimit {
                break;
            }
        }
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
}

/// What milestone M19 is for: a file is deleted and comes back, another is
/// changed in Edit and closed without saving, and opens with the change, which is
/// then saved. Log Out keeps what is not saved.
#[test]
fn nothing_is_lost_in_a_session() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::without_password(disk);
    let session = b"su -c 'mkdir /t; echo first >/t/a; echo second >/t/b; workspace && \
        cat /t/a /t/b && cat /home/.edit/*'; exit\n";
    let (stop, output) = run_on(disk, 0, session, |system, input| {
        let at = (760 * WIDTH_PIXELS + 630) as usize;
        while i64::from(system.picture().pixels[at].value()) != look::DESKTOP {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle_desk(system)?;
        let steps: [&[u8]; 11] = [
            b"t\x1b[Ca", // the file /t/a,
            b"\x1b[3~",  // deleted
            b"\x1bz",    // and back;
            b"\x1b[F\r", // /t/b in Edit,
            b"kept ",    // changed
            b"\x1bw",    // and closed,
            b"\r",       // and opened again,
            b"\x1bs",    // and saved,
            b"and this", // and changed once more,
            b"\x1bs",    // and saved,
            b"!",        // and changed by what would join the change before.
        ];
        for (i, keys) in steps.into_iter().enumerate() {
            let before = system.picture();
            input.type_in(keys);
            settle_desk_changed(system, &before)?;
            system.run(Some(system.steps() + 8_000_000))?;
            keep(&format!("session-{i}"), &system.picture());
        }
        // The system's tile, and Log Out in its menu.
        for (x, y) in [(982, 40), (900, 96)] {
            system.push_pointer(PointerEvent::Press { x, y, button: 1 });
            system.push_pointer(PointerEvent::Release { x, y, button: 1 });
            if system.run(Some(system.steps() + 3_000_000))? != Stop::StepLimit {
                break;
            }
        }
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let told: Vec<&str> = output.lines().map(str::trim_end).collect();
    let from = told.iter().rposition(|l| l.ends_with("first"));
    let rest = &told[from.expect("the file is back")..];
    assert!(rest[0].ends_with("first"), "{rest:?}");
    assert_eq!(rest[1..3], ["and thiskept second", "/t/b"], "{rest:?}");
    // The draft has no process any more.
    assert_eq!(rest[4..6], ["", "and this!kept second"], "{rest:?}");
}

/// Files opens a picture in Paint (ADR-0076): one made by `printf` in `P3`,
/// with a red pixel and a blue one, which Paint saves in `P6`.
#[test]
fn files_opens_pictures_in_paint() {
    use tvm::screen::{PointerEvent, pixel};
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let disk = tos::without_password(disk);
    let session = b"su -c \"mkdir /t; printf 'P3 2 1 26 26 0 0 0 0 26\\n' >/t/p.ppm; \
        workspace && wc -c /t/p.ppm\"; exit\n";
    let (stop, output) = run_on(disk, 0, session, |system, input| {
        let at = (760 * WIDTH_PIXELS + 630) as usize;
        while i64::from(system.picture().pixels[at].value()) != look::DESKTOP {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle_desk(system)?;
        // The file /t/p.ppm, opened, and saved.
        for (i, keys) in [&b"t\x1b[Cp"[..], b"\r", b"\x1bs"].into_iter().enumerate() {
            let before = system.picture();
            input.type_in(keys);
            settle_desk_changed(system, &before)?;
            system.run(Some(system.steps() + 8_000_000))?;
            keep(&format!("picture-{i}"), &system.picture());
            if i == 1 {
                // The red pixel, with the blue one at its right.
                let shown = system.picture();
                let (red, blue) = (pixel(13, -13, -13), pixel(-13, -13, 13));
                let value = |i: usize| i64::from(shown.pixels[i].value());
                let found =
                    (0..shown.pixels.len() - 1).any(|i| value(i) == red && value(i + 1) == blue);
                assert!(found, "the picture is shown");
            }
        }
        // The system's tile, and Log Out in its menu.
        for (x, y) in [(982, 40), (900, 96)] {
            system.push_pointer(PointerEvent::Press { x, y, button: 1 });
            system.push_pointer(PointerEvent::Release { x, y, button: 1 });
            if system.run(Some(system.steps() + 3_000_000))? != Stop::StepLimit {
                break;
            }
        }
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    // P6, 2 1 and 26, each with a new line, then 6 octets.
    assert!(output.contains("16 /t/p.ppm"), "{output}");
}

/// What milestone M22 is for: a drawing of 512 × 352 pixels, made in the Paint
/// of the Workspace, is saved on a new system disk, which had no room for it.
#[test]
fn the_workspace_saves_a_drawing() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    assert_eq!(tos::mkfs::check(&disk), [""; 0]);
    let session = b"workspace && wc -c /home/me/Untitled.ppm; exit\n";
    let (stop, output, disk) = run_keeping(disk, 0, session, |system, input| {
        let at = (760 * WIDTH_PIXELS + 630) as usize;
        while i64::from(system.picture().pixels[at].value()) != look::DESKTOP {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle_desk(system)?;
        let press = |x, y| PointerEvent::Press { x, y, button: 1 };
        let release = |x, y| PointerEvent::Release { x, y, button: 1 };
        let keys = |system: &mut System<Typed, Vec<u8>>, name: &str, keys: &[u8]| {
            let before = system.picture();
            input.type_in(keys);
            settle_desk_changed(system, &before)?;
            system.run(Some(system.steps() + 8_000_000))?;
            keep(name, &system.picture());
            std::io::Result::Ok(())
        };
        // Its tile in the Dock opens Paint.
        let before = system.picture();
        system.push_pointer(press(982, 430));
        system.push_pointer(release(982, 430));
        settle_desk_changed(system, &before)?;
        system.run(Some(system.steps() + 8_000_000))?;
        keep("drawing-0", &system.picture());
        let before = system.picture();
        for e in [
            press(500, 300),
            PointerEvent::Move { x: 560, y: 340 },
            release(600, 340),
        ] {
            system.push_pointer(e);
            settle_desk(system)?;
        }
        assert!(system.picture() != before, "nothing was drawn");
        keys(system, "drawing-2", b"\x1bS")?;
        keys(system, "drawing-3", b"\r")?;
        // The system's tile, and Log Out in its menu.
        for (x, y) in [(982, 40), (900, 96)] {
            system.push_pointer(press(x, y));
            system.push_pointer(release(x, y));
            if system.run(Some(system.steps() + 3_000_000))? != Stop::StepLimit {
                break;
            }
        }
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    // Three octets for each pixel, and 14 before them.
    assert!(output.contains("540686 /home/me/Untitled.ppm"), "{output}");
    assert_eq!(tos::mkfs::check(&disk), [""; 0]);
}

/// The sequences that the terminal of a window follows (ADR-0089).
#[test]
#[expect(clippy::too_many_lines, reason = "one line for each that it shows")]
fn a_terminal_follows_sequences() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/cells.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_program(&program, 0, b"", |system, _| system.run(Some(LIMIT)));
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let expected = [
        "letters:",
        "  one|",
        "  two|",
        "  |",
        "  |",
        "  at 1, 3",
        "the last column waits:",
        "  0123456789|",
        "  |",
        "  at 2, 10",
        "and then wraps:",
        "  0123456789|",
        "  ac|",
        "  at 3, 2",
        "a line goes up:",
        "  one|",
        "  two|",
        "  0123456789|",
        "  ac|",
        "  new     x|",
        "  at 3, 9",
        "erase:",
        "  tw|",
        "    23456789|",
        "  ac|",
        "  n|",
        "  at 3, 1",
        "scrolls in part:",
        "  a|",
        "  c|",
        "  e|",
        "  d|",
        "  at 2, 1",
        "and back:",
        "  a|",
        "  f|",
        "  c|",
        "  d|",
        "  at 0, 0",
        "a line in, one out:",
        "  a|",
        "  |",
        "  f|",
        "  |",
        "  at 3, 0",
        "letters in and out:",
        "  1 45|",
        "  |",
        "  f|",
        "  |",
        "  at 0, 4",
        "moves stop at the edges:",
        "  1 45|",
        "        !|",
        "  f|",
        "  |",
        "  at 1, 7",
        "letters with styles:",
        "  ABCDEF!|",
        "  f|",
        "  |",
        "  at 1, 6",
        "styles: 33 37 1280 1280 2 0",
        "another screen:",
        "  full|",
        "  |",
        "  |",
        "  |",
        "  at 0, 4",
        "and the first again:",
        "  1 45|",
        "  ABCDEF!|",
        "  f|",
        "  |",
        "  at 1, 6",
        "UTF-8:",
        "  é−z|",
        "  |",
        "  |",
        "  |",
        "  at 0, 3",
        "a letter in two parts:",
        "  é−z�|",
        "  |",
        "  |",
        "  |",
        "  at 0, 4",
        ":",
        "  é−z�ç|",
        "  |",
        "  |",
        "  |",
        "  at 0, 5",
        "letters of two cells:",
        "  é−z�ç日本|",
        "  語x|",
        "  |",
        "  |",
        "  at 1, 3",
        "and what is over half of one:",
        "  é−z�ç -本|",
        "  語x|",
        "  |",
        "  |",
        "  at 0, 7",
        "answer: ESC[1;4R",
        "answer: ESC[?6c",
        "answer: ESC[0n",
        "questions:",
        "  |",
        "  at 0, 3",
        "a title, and what is not known:",
        "  |",
        "  at 0, 3",
        "title hello é, cursor false, keys true",
        "cut in the middle:",
        "  |",
        "  at 0, 3",
        ":",
        "     .|",
        "  |",
        "  at 2, 4",
        "above: 1",
    ];
    assert_eq!(output.lines().collect::<Vec<_>>(), expected);
}

/// Terminal (ADR-0089): a shell in a window, whose jobs stop and go on, with a
/// full-screen program in it, and what it does while the desktop goes on.
#[test]
fn the_workspace_runs_a_shell() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let session = b"workspace; cat out; exit\n";
    let (stop, output, disk) = run_keeping(disk, 0, session, |system, input| {
        let at = (760 * WIDTH_PIXELS + 630) as usize;
        while i64::from(system.picture().pixels[at].value()) != look::DESKTOP {
            let stop = system.run(Some(system.steps() + 100_000))?;
            if stop != Stop::StepLimit || system.steps() >= LIMIT {
                return Ok(stop);
            }
        }
        settle_desk(system)?;
        let click = |system: &mut System<Typed, Vec<u8>>, x, y| {
            system.push_pointer(PointerEvent::Press { x, y, button: 1 });
            system.push_pointer(PointerEvent::Release { x, y, button: 1 });
            system.run(Some(system.steps() + 12_000_000))
        };
        click(system, 982, 495)?;
        keep("terminal-0", &system.picture());
        let steps: [(&str, &[u8]); 7] = [
            ("ls", b"ls -l /\r"),
            ("size", b"stty size >out; cat\r"),
            ("stop", b"one\r\x1a"),
            ("jobs", b"jobs; jobs >>out; kill %1\r"),
            ("edit", b"edit out\r"),
            ("typed", b"first \x13"),
            ("back", b"\x11"),
        ];
        for (name, keys) in steps {
            let before = system.steps();
            input.type_in(keys);
            system.run(Some(system.steps() + 25_000_000))?;
            eprintln!("{name}: {}", system.steps() - before);
            keep(&format!("terminal-{name}"), &system.picture());
        }
        // The first line, "/home/me $ ls -l /", from its seventh letter on:
        // the mouse selects "me", and two keys copy it and type it.
        for e in [
            PointerEvent::Press {
                x: 193 + 6 * 8,
                y: 104,
                button: 1,
            },
            PointerEvent::Move {
                x: 193 + 7 * 8,
                y: 104,
            },
            PointerEvent::Release {
                x: 193 + 7 * 8,
                y: 104,
                button: 1,
            },
        ] {
            system.push_pointer(e);
            system.run(Some(system.steps() + 5_000_000))?;
        }
        for (name, keys) in [
            ("copied", &b"\x1bc"[..]),
            ("pasted", b"echo >>out \x1bv; sleep 1000\r"),
            ("closing", b"\x1bw"),
            ("closed", b"\r"),
        ] {
            input.type_in(keys);
            system.run(Some(system.steps() + 25_000_000))?;
            keep(&format!("terminal-{name}"), &system.picture());
        }
        // The system's tile, and Log Out in its menu.
        click(system, 982, 40)?;
        click(system, 900, 96)?;
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let out = output.split("cat out; exit\n").nth(1);
    assert_eq!(
        out,
        Some("first 24 80\n[1]+ stopped  cat\nme\n"),
        "{output:?}"
    );
    assert_eq!(tos::mkfs::check(&disk), [""; 0]);
}

/// The colors of the night (ADR-0064), chosen in the menu of the system's tile,
/// are kept for the next session.
#[test]
fn the_night_is_kept() {
    use tvm::screen::PointerEvent;
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = run_on(disk, 0, b"workspace\n", |system, input| {
        // Runs until the desktop, at the bottom, has a color.
        let until = |system: &mut System<Typed, Vec<u8>>, color| {
            let start = system.steps();
            let at = (760 * WIDTH_PIXELS + 630) as usize;
            while i64::from(system.picture().pixels[at].value()) != color {
                assert!(
                    system.steps() < start + LIMIT,
                    "the desktop is not {color}: {}",
                    String::from_utf8_lossy(&system.board().console.output())
                );
                if system.run(Some(system.steps() + 100_000))? != Stop::StepLimit {
                    break;
                }
            }
            settle_desk(system)
        };
        let click = |system: &mut System<Typed, Vec<u8>>, x, y| {
            system.push_pointer(PointerEvent::Press { x, y, button: 1 });
            system.push_pointer(PointerEvent::Release { x, y, button: 1 });
            settle_desk(system)
        };
        // The logo in the tile of the system: its minus, its zero, its plus, and
        // the tile between them.
        let logo = |system: &System<Typed, Vec<u8>>| {
            [(969, 29), (983, 47), (995, 29), (969, 47)].map(|(x, y)| {
                i64::from(system.picture().pixels[(y * WIDTH_PIXELS + x) as usize].value())
            })
        };
        until(system, look::DESKTOP)?;
        assert_eq!(
            logo(system),
            [look::NIGHT_MINUS, 9841, look::NIGHT_ACCENT, look::TITLE_KEY]
        );
        keep("day", &system.picture());
        click(system, 982, 40)?;
        click(system, 900, 48)?; // Night
        until(system, look::NIGHT_DESKTOP)?;
        assert_eq!(
            logo(system),
            [look::NIGHT_MINUS, -8327, look::NIGHT_ACCENT, 8327]
        );
        keep("night", &system.picture());
        // The Calculator and the Trit Inspector, where a click on a trit that is
        // 0 makes it +1.
        let open = |system: &mut System<Typed, Vec<u8>>, x, y| {
            let before = system.picture();
            system.push_pointer(PointerEvent::Press { x, y, button: 1 });
            system.push_pointer(PointerEvent::Release { x, y, button: 1 });
            settle_desk_changed(system, &before)
        };
        open(system, 982, 235)?;
        open(system, 982, 300)?;
        let trits = |system: &System<Typed, Vec<u8>>| {
            // At the left of the sign of two trits, t17 and t16.
            [453, 477].map(|x| {
                i64::from(system.picture().pixels[(283 * WIDTH_PIXELS + x) as usize].value())
            })
        };
        keep("night-trits", &system.picture());
        assert_eq!(trits(system), [look::NIGHT_SUNKEN; 2]);
        open(system, 484, 291)?;
        keep("night-changed", &system.picture());
        assert_eq!(trits(system), [look::NIGHT_SUNKEN, look::NIGHT_ACCENT]);
        // Log Out, in the same menu; and the Workspace again.
        click(system, 982, 40)?;
        click(system, 900, 96)?;
        until(system, 0)?;
        settle_desk(system)?;
        input.type_in(b"cat /home/me/.preferences/Desktop\nworkspace\n");
        until(system, look::NIGHT_DESKTOP)?;
        // Day, and out.
        click(system, 982, 40)?;
        click(system, 900, 24)?;
        until(system, look::DESKTOP)?;
        click(system, 982, 40)?;
        click(system, 900, 96)?;
        until(system, 0)?;
        settle_desk(system)?;
        input.type_in(b"cat /home/me/.preferences/Desktop\nexit\n");
        system.run(Some(system.steps() + LIMIT))
    });
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let night = output.find("look night\n").expect("the night is kept");
    assert!(output[night..].contains("look day\n"), "{output}");
}
