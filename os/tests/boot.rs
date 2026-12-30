//! Boots Triune OS on TVM's full platform and checks what it does: the M4
//! demo, files that outlive a boot, preemption, pipes and errors.
//!
//! `cargo test -p tos --test boot -- --ignored --nocapture profile` runs a
//! session while sampling `pc`, and prints where the kernel spends its time.

mod screen;
mod typing;

use std::cell::{Cell, RefCell};
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
use std::rc::Rc;

use tos::mkfs::Fs;
use tvm::device::{Arrival, Disk, Input};
use tvm::machine::{Config, Stop};
use tvm::platform::System;
use typing::{AtMarkers, SharedOutput};

/// No session needs more instructions than this.
const LIMIT: u64 = 200_000_000;

/// RAM for the tests: 3¹⁴ trytes, 2187 pages.
const RAM: usize = 4_782_969;

/// A disk image that outlives the machine that uses it.
#[derive(Clone, Debug)]
struct SharedDisk(Rc<RefCell<Cursor<Vec<u8>>>>);

impl Read for SharedDisk {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.borrow_mut().read(buf)
    }
}

impl Write for SharedDisk {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for SharedDisk {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.0.borrow_mut().seek(pos)
    }
}

/// A disk with `/dev/console`, `/tmp` and the given programs, `(path, program)`.
fn disk(programs: &[(&str, &str)]) -> SharedDisk {
    disk_with(programs, &[])
}

/// A disk as `disk` makes it, with the given files too, `(path, text)`.
fn disk_with(programs: &[(&str, &str)], files: &[(&str, &str)]) -> SharedDisk {
    let mut fs = Fs::new(2200, 100);
    fs.add_device("/dev/console", 1).unwrap();
    tos::add_terminals(&mut fs).unwrap();
    fs.mkdir("/tmp").unwrap();
    tos::add_libraries(&mut fs).unwrap();
    for (path, name) in programs {
        let exec = tos::program(name).unwrap_or_else(|e| panic!("{name}: {}", e.join("\n")));
        fs.add_file(path, &exec.to_octets()).unwrap();
    }
    for (path, text) in files {
        fs.add_file(path, text.as_bytes()).unwrap();
    }
    SharedDisk(Rc::new(RefCell::new(Cursor::new(fs.image().unwrap()))))
}

/// The system disk of `tos`.
fn system_disk() -> SharedDisk {
    let image = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    SharedDisk(Rc::new(RefCell::new(Cursor::new(image))))
}

/// Boots the system on `disk` with `input` on the console; returns how the
/// machine stopped and what it wrote after the kernel's two lines of boot
/// messages, which give sizes that depend on the build.
fn boot(disk: &SharedDisk, input: &[u8]) -> (Stop, String) {
    boot_at(disk, input, 0)
}

/// Boots as `boot` does, with the real-time clock at `epoch` seconds since
/// 1970 at reset.
fn boot_at(disk: &SharedDisk, input: &[u8], epoch: i64) -> (Stop, String) {
    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let config = Config { ram_size: RAM };
    let mut system =
        System::boot(config, &firmware, Some(&kernel), input, Vec::new()).expect("boots");
    system.attach_disk(Disk::new(Box::new(disk.clone())).expect("a disk"));
    system.set_epoch(tisa::Word::new(epoch.into()).expect("a word"));
    let stop = system.run(Some(LIMIT)).expect("no host I/O error");
    let output = String::from_utf8_lossy(&system.into_output()).into_owned();
    let mut lines = output.splitn(3, '\n');
    assert_eq!(lines.next(), Some("Triune OS for TRIUNE, M4"), "{output}");
    assert!(
        lines.next().is_some_and(|l| l.starts_with("memory: ")),
        "{output}"
    );
    (stop, lines.next().unwrap_or("").to_owned())
}

const MOTD: &str = "Welcome to Triune OS, a Unix-like system on a balanced-ternary machine.\n\
                    Type ls /bin to see the commands.\n\
                    root has no password yet. Run su to choose one, before another program does.\n";

#[test]
fn init_runs_the_shell_with_its_arguments() {
    let disk = disk(&[("/bin/init", "init"), ("/bin/sh", "hello")]);
    let (stop, output) = boot(&disk, b"");
    assert_eq!(stop, Stop::Exit(0));
    assert_eq!(output, "hello from Triune OS, pid 2\nargv[0] = sh\n");
}

/// The M4 demo: Triune OS boots to a shell prompt, and the shell runs
/// commands with files, directories, pipes and redirections, a background
/// process that the timer preempts, and a process that faults.
#[test]
fn the_m4_demo_boots_to_a_shell() {
    let input = "uname -a\n\
                 ls /bin\n\
                 mkdir w\n\
                 cd w\n\
                 echo 'ternary is balanced' > notes.txt\n\
                 echo 'binary is not' >> notes.txt\n\
                 cat notes.txt\n\
                 grep balanced notes.txt | wc -c\n\
                 ls -l\n\
                 cp notes.txt copy.txt\n\
                 rm copy.txt\n\
                 ls\n\
                 spin &\n\
                 echo the shell runs while spin computes\n\
                 kill -9 15\n\
                 fault\n\
                 cat /nonexistent\n\
                 cd /\n\
                 exit 7\n";
    let (stop, output) = boot(&system_disk(), input.as_bytes());
    assert_eq!(stop, Stop::Exit(7), "{output}");
    let expected = format!(
        "{MOTD}\
         /home/me $ uname -a\n\
         Triune triune 0.4 M4 triune\n\
         /home/me $ ls /bin\n\
         [\nawk\nbasename\ncalc\ncat\ncc\nchmod\nchown\nclear\ncmp\ncp\ncut\ndate\ndescribe\ndiff\ndirname\necho\nedit\nenv\nfalse\nfault\nfetch\nfiles\nfind\ngallery\ngrep\ngroupadd\ngroupdel\nhalt\nhead\nhello\nhttpd\nid\ninit\nkill\nkilo\nln\nlogin\nls\nlua\nmake\nman\nmkdir\nmkfifo\nmore\nmv\nnamed\nnc\nnet\nnice\npaint\npasswd\nping\nprintf\nprofile\nps\npwd\nreadlink\nrenice\nrm\nsed\nsh\nshapes\nsleep\nsnake\nsort\nspin\nstty\nsu\nsums\nsync\ntail\ntar\ntas\ntee\ntest\ntld\ntouch\ntr\ntrace\ntrits\ntrue\ntty\nuname\nuniq\nuseradd\nuserdel\nusermod\nwc\nwelcome\nwindow\nwindows\nworkspace\nxargs\nyes\nzforth\nzoo\n\
         /home/me $ mkdir w\n\
         /home/me $ cd w\n\
         /home/me/w $ echo 'ternary is balanced' > notes.txt\n\
         /home/me/w $ echo 'binary is not' >> notes.txt\n\
         /home/me/w $ cat notes.txt\n\
         ternary is balanced\n\
         binary is not\n\
         /home/me/w $ grep balanced notes.txt | wc -c\n     20\n\
         /home/me/w $ ls -l\n\
         -rw-r--r--   1 me    me          34 1970-01-01 notes.txt\n\
         /home/me/w $ cp notes.txt copy.txt\n\
         /home/me/w $ rm copy.txt\n\
         /home/me/w $ ls\n\
         notes.txt\n\
         /home/me/w $ spin &\n\
         [1] 15\n\
         /home/me/w $ echo the shell runs while spin computes\n\
         the shell runs while spin computes\n\
         /home/me/w $ kill -9 15\n\
         [1] signal 9  spin\n\
         /home/me/w $ fault\n\
         writing to address 0...\n\
         [kernel] pid 18 (fault): store-page-fault at address 0\n\
         sh: process 18: segmentation fault\n\
         /home/me/w $ cat /nonexistent\n\
         cat: /nonexistent: No such file or directory\n\
         /home/me/w $ cd /\n\
         / $ exit 7\n"
    );
    assert_eq!(output, expected);
}

#[test]
fn files_outlive_a_boot() {
    let disk = system_disk();
    let (stop, _) = boot(&disk, b"echo kept > /tmp/note\nmkdir /tmp/dir\n");
    assert_eq!(stop, Stop::Exit(0));
    let (stop, output) = boot(&disk, b"cat /tmp/note\nls /tmp\n");
    assert_eq!(stop, Stop::Exit(0));
    assert_eq!(
        output,
        format!(
            "{MOTD}/home/me $ cat /tmp/note\nkept\n/home/me $ ls /tmp\ndir\nnote\n/home/me $ \n"
        )
    );
}

#[test]
fn a_pipe_carries_a_whole_program() {
    let size = tos::program("sh").unwrap().to_octets().len();
    let (stop, output) = boot(&system_disk(), b"cat /bin/sh | wc -c\n");
    assert_eq!(stop, Stop::Exit(0));
    assert_eq!(
        output,
        format!("{MOTD}/home/me $ cat /bin/sh | wc -c\n{size:7}\n/home/me $ \n")
    );
}

#[test]
fn errors_come_back_as_errno() {
    let input = "cd /bin/sh\nrm -d /bin\nmkdir /tmp\nrm /tmp\nnosuch\nexit\n";
    let (stop, output) = boot(&system_disk(), input.as_bytes());
    assert_eq!(stop, Stop::Exit(127), "the status of the last command");
    assert_eq!(
        output,
        format!(
            "{MOTD}\
             /home/me $ cd /bin/sh\nsh: cd: /bin/sh: Not a directory\n\
             /home/me $ rm -d /bin\nrm: /bin: Permission denied\n\
             /home/me $ mkdir /tmp\nmkdir: /tmp: File exists\n\
             /home/me $ rm /tmp\nrm: /tmp: Permission denied\n\
             /home/me $ nosuch\nsh: nosuch: command not found\n\
             /home/me $ exit\n"
        )
    );
}

/// The utilities written in Triune Objective-C (milestone M6) behave as
/// their C versions did: the same output, error messages and exit status.
#[test]
fn the_utilities_in_tobjc_behave_as_in_c() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/echo", "echo"),
        ("/bin/wc", "wc"),
        ("/bin/ls", "ls"),
    ]);
    let input = "echo one two three > /tmp/a\n\
                 echo '  four  five' >> /tmp/a\n\
                 wc /tmp/a\n\
                 wc -l /tmp/a /tmp/a\n\
                 wc -cw /tmp/a\n\
                 echo six seven | wc\n\
                 wc -x /tmp/a\n\
                 echo hidden > /tmp/.b\n\
                 ls /tmp\n\
                 ls -a /tmp\n\
                 ls -l /tmp /dev\n\
                 ls -al /tmp/a\n\
                 ls /\n\
                 ls /nothing /tmp\n\
                 ls -z\n\
                 wc /tmp/nothing /tmp/a\n\
                 exit\n";
    let (stop, output) = boot(&disk, input.as_bytes());
    assert_eq!(stop, Stop::Exit(1), "the status of the last command");
    assert_eq!(
        output,
        "/ $ echo one two three > /tmp/a\n\
         / $ echo '  four  five' >> /tmp/a\n\
         / $ wc /tmp/a\n      2       5      27 /tmp/a\n\
         / $ wc -l /tmp/a /tmp/a\n      2 /tmp/a\n      2 /tmp/a\n      4 total\n\
         / $ wc -cw /tmp/a\n      5      27 /tmp/a\n\
         / $ echo six seven | wc\n      1       2      10\n\
         / $ wc -x /tmp/a\nwc: invalid option -- 'x'\n\
         usage: wc [-clmw] [FILE...]\n\
         / $ echo hidden > /tmp/.b\n\
         / $ ls /tmp\na\n\
         / $ ls -a /tmp\n.\n..\n.b\na\n\
         / $ ls -l /tmp /dev\n\
         /dev:\n\
         crw-rw-rw-   1 0     0            0 1970-01-01 console\n\
         crw-rw-rw-   1 0     0            0 1970-01-01 ptmx\n\
         drwxr-xr-x   2 0     0         2187 1970-01-01 pts\n\
         crw-rw-rw-   1 0     0            0 1970-01-01 tty\n\n\
         /tmp:\n\
         -rw-r--r--   1 0     0           27 1970-01-01 a\n\
         / $ ls -al /tmp/a\n-rw-r--r--   1 0     0           27 1970-01-01 /tmp/a\n\
         / $ ls /\nbin\ndev\nlib\ntmp\n\
         / $ ls /nothing /tmp\nls: /nothing: No such file or directory\n/tmp:\na\n\
         / $ ls -z\nls: invalid option -- 'z'\n\
         usage: ls [-1aAdFilrRSt] [FILE...]\n\
         / $ wc /tmp/nothing /tmp/a\n\
         wc: /tmp/nothing: No such file or directory\n      2       5      27 /tmp/a\n      2       5      27 total\n\
         / $ exit\n"
    );
}

/// The `echo`, `cat`, `pwd`, `mkdir` and `cp` written in Triune Objective-C: the
/// expected output is that of their C versions.
#[test]
fn the_file_utilities_in_tobjc_behave_as_in_c() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/echo", "echo"),
        ("/bin/cat", "cat"),
        ("/bin/pwd", "pwd"),
        ("/bin/mkdir", "mkdir"),
        ("/bin/cp", "cp"),
    ]);
    let input = "echo one two three > /tmp/a\n\
                 echo '  four  five' >> /tmp/a\n\
                 echo\n\
                 echo -n no new line\n\
                 echo\n\
                 cat /tmp/a\n\
                 cat /tmp/a /nothing /tmp/a\n\
                 echo piped | cat\n\
                 cat < /tmp/a\n\
                 pwd\n\
                 mkdir /tmp/d /tmp/e\n\
                 mkdir /tmp/d\n\
                 mkdir\n\
                 cd /tmp/d\n\
                 pwd\n\
                 cd /\n\
                 cp /tmp/a /tmp/d/c\n\
                 cat /tmp/d/c\n\
                 cp /nothing /tmp/x\n\
                 cp /tmp/a /nodir/x\n\
                 cp /tmp/a\n\
                 exit\n";
    let (stop, output) = boot(&disk, input.as_bytes());
    assert_eq!(stop, Stop::Exit(2), "the status of the last command");
    assert_eq!(
        output,
        "/ $ echo one two three > /tmp/a\n\
         / $ echo '  four  five' >> /tmp/a\n\
         / $ echo\n\
         \n\
         / $ echo -n no new line\n\
         no new line/ $ echo\n\
         \n\
         / $ cat /tmp/a\n\
         one two three\n\
         \x20 four  five\n\
         / $ cat /tmp/a /nothing /tmp/a\n\
         one two three\n\
         \x20 four  five\n\
         cat: /nothing: No such file or directory\n\
         one two three\n\
         \x20 four  five\n\
         / $ echo piped | cat\n\
         piped\n\
         / $ cat < /tmp/a\n\
         one two three\n\
         \x20 four  five\n\
         / $ pwd\n\
         /\n\
         / $ mkdir /tmp/d /tmp/e\n\
         / $ mkdir /tmp/d\n\
         mkdir: /tmp/d: File exists\n\
         / $ mkdir\n\
         usage: mkdir [-p] [-m MODE] DIRECTORY...\n\
         / $ cd /tmp/d\n\
         /tmp/d $ pwd\n\
         /tmp/d\n\
         /tmp/d $ cd /\n\
         / $ cp /tmp/a /tmp/d/c\n\
         / $ cat /tmp/d/c\n\
         one two three\n\
         \x20 four  five\n\
         / $ cp /nothing /tmp/x\n\
         cp: /nothing: No such file or directory\n\
         / $ cp /tmp/a /nodir/x\n\
         cp: /nodir/x: No such file or directory\n\
         / $ cp /tmp/a\n\
         usage: cp [-fipr] FROM TO, or cp [-fipr] FILE... DIRECTORY\n\
         / $ exit\n"
    );
}

/// The `grep` and `rm` written in Triune Objective-C: the expected output is that
/// of their C versions.
#[test]
fn grep_and_rm_in_tobjc_behave_as_in_c() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/echo", "echo"),
        ("/bin/cat", "cat"),
        ("/bin/mkdir", "mkdir"),
        ("/bin/cp", "cp"),
        ("/bin/grep", "grep"),
        ("/bin/rm", "rm"),
    ]);
    let input = "echo one two three > /tmp/a\n\
                 echo '  four  five' >> /tmp/a\n\
                 mkdir /tmp/d /tmp/e\n\
                 cp /tmp/a /tmp/d/c\n\
                 grep four /tmp/a\n\
                 grep -v four /tmp/a /tmp/d/c\n\
                 grep -c o /tmp/a /tmp/d/c\n\
                 grep -c zzz /tmp/a\n\
                 grep -v -c '' /tmp/a\n\
                 echo hello | grep ell\n\
                 grep x /nothing\n\
                 grep\n\
                 rm /tmp/d\n\
                 rm -d /tmp/d\n\
                 rm /tmp/d/c\n\
                 rm -d /tmp/d /tmp/e /tmp/a\n\
                 rm /nothing\n\
                 rm\n\
                 cat /tmp/a\n\
                 exit\n";
    let (stop, output) = boot(&disk, input.as_bytes());
    assert_eq!(stop, Stop::Exit(1), "the status of the last command");
    assert_eq!(
        output,
        "/ $ echo one two three > /tmp/a\n\
         / $ echo '  four  five' >> /tmp/a\n\
         / $ mkdir /tmp/d /tmp/e\n\
         / $ cp /tmp/a /tmp/d/c\n\
         / $ grep four /tmp/a\n\
         \x20 four  five\n\
         / $ grep -v four /tmp/a /tmp/d/c\n\
         /tmp/a:one two three\n\
         /tmp/d/c:one two three\n\
         / $ grep -c o /tmp/a /tmp/d/c\n\
         /tmp/a:2\n\
         /tmp/d/c:2\n\
         / $ grep -c zzz /tmp/a\n\
         0\n\
         / $ grep -v -c '' /tmp/a\n\
         0\n\
         / $ echo hello | grep ell\n\
         hello\n\
         / $ grep x /nothing\n\
         grep: /nothing: No such file or directory\n\
         / $ grep\n\
         usage: grep [-EF] [-chHilnqrsvwx] [-e EXPRESSION] [-f FILE] [EXPRESSION] [FILE...]\n\
         / $ rm /tmp/d\n\
         rm: /tmp/d: Is a directory\n\
         / $ rm -d /tmp/d\n\
         rm: /tmp/d: Directory not empty\n\
         / $ rm /tmp/d/c\n\
         / $ rm -d /tmp/d /tmp/e /tmp/a\n\
         / $ rm /nothing\n\
         rm: /nothing: No such file or directory\n\
         / $ rm\n\
         usage: rm [-dfir] FILE...\n\
         / $ cat /tmp/a\n\
         cat: /tmp/a: No such file or directory\n\
         / $ exit\n"
    );
}

/// The `uname`, `kill` and `hello` written in Triune Objective-C: the expected
/// output is that of their C versions.
#[test]
fn the_process_utilities_in_tobjc_behave_as_in_c() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/uname", "uname"),
        ("/bin/kill", "kill"),
        ("/bin/hello", "hello"),
        ("/bin/spin", "spin"),
    ]);
    let input = "uname\n\
                 uname -a\n\
                 uname -x\n\
                 hello one 'two three'\n\
                 kill\n\
                 kill 99\n\
                 kill -9 99 98\n\
                 spin &\n\
                 kill 10\n\
                 wait\n\
                 exit\n";
    let (stop, output) = boot(&disk, input.as_bytes());
    assert_eq!(stop, Stop::Exit(0), "the status of the last command");
    assert_eq!(
        output,
        "/ $ uname\n\
         Triune\n\
         / $ uname -a\n\
         Triune triune 0.4 M4 triune\n\
         / $ uname -x\n\
         Triune\n\
         / $ hello one 'two three'\n\
         hello from Triune OS, pid 6\n\
         argv[0] = hello\n\
         argv[1] = one\n\
         argv[2] = two three\n\
         / $ kill\n\
         usage: kill [-SIGNAL | -s SIGNAL] [--] ID..., or kill -l\n\
         / $ kill 99\n\
         kill: 99: No such process\n\
         / $ kill -9 99 98\n\
         kill: 99: No such process\n\
         kill: 98: No such process\n\
         / $ spin &\n\
         [1] 10\n\
         / $ kill 10\n\
         [1] signal 15  spin\n\
         / $ wait\n\
         / $ exit\n"
    );
}

/// The environment that `init` gives the shell reaches its commands, and
/// `env` changes it for the command it runs (ADR-0041).
#[test]
fn programs_receive_an_environment() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/env", "env"),
        ("/bin/echo", "echo"),
    ]);
    let input = "env\n\
                 env X=1 Y=a=b env\n\
                 env -i env\n\
                 env -i X=1 env\n\
                 env X=1 echo hi\n\
                 env =1 env\n\
                 env X=1 nothing\n\
                 exit\n";
    let (stop, output) = boot(&disk, input.as_bytes());
    assert_eq!(stop, Stop::Exit(127), "the status of the last command");
    assert_eq!(
        output,
        "/ $ env\n\
         PATH=/bin\n\
         HOME=/\n\
         / $ env X=1 Y=a=b env\n\
         PATH=/bin\n\
         HOME=/\n\
         X=1\n\
         Y=a=b\n\
         / $ env -i env\n\
         / $ env -i X=1 env\n\
         X=1\n\
         / $ env X=1 echo hi\n\
         hi\n\
         / $ env =1 env\n\
         env: : Invalid argument\n\
         / $ env X=1 nothing\n\
         env: nothing: No such file or directory\n\
         / $ exit\n"
    );
}

/// The file utilities of milestone M10 (ADR-0042).
#[test]
fn files_move_link_and_sort() {
    let names = [
        "init", "sh", "echo", "cat", "ls", "mkdir", "mv", "ln", "touch", "head", "tail", "sort",
        "uniq", "tee", "test",
    ];
    let paths: Vec<String> = names.iter().map(|n| format!("/bin/{n}")).collect();
    let mut programs: Vec<(&str, &str)> = paths.iter().map(String::as_str).zip(names).collect();
    programs.push(("/bin/[", "test"));
    let disk = disk(&programs);
    let input = "mkdir /w\n\
                 cd /w\n\
                 echo 3 > n\n\
                 echo 10 >> n\n\
                 echo 2 >> n\n\
                 mv n m\n\
                 ln m l\n\
                 touch t\n\
                 ls -l\n\
                 ln m l\n\
                 mkdir d\n\
                 mv d d/e\n\
                 mv m l d\n\
                 ls d\n\
                 sort d/m\n\
                 sort -rn d/m\n\
                 cat d/m d/l | sort -n | uniq -c\n\
                 head -n 2 d/m\n\
                 tail -n 1 d/m\n\
                 head -n 1 d/m d/l\n\
                 echo hi | tee a b\n\
                 cat b\n\
                 [ 1 -lt 2\n\
                 test -d /w -a ! -f /w\n\
                 test 1 -eq x\n\
                 exit\n";
    let (stop, output) = boot(&disk, input.as_bytes());
    assert_eq!(stop, Stop::Exit(2), "the status of the last command");
    assert_eq!(
        output,
        "/ $ mkdir /w\n\
         / $ cd /w\n\
         /w $ echo 3 > n\n\
         /w $ echo 10 >> n\n\
         /w $ echo 2 >> n\n\
         /w $ mv n m\n\
         /w $ ln m l\n\
         /w $ touch t\n\
         /w $ ls -l\n\
         -rw-r--r--   2 0     0            7 1970-01-01 l\n\
         -rw-r--r--   2 0     0            7 1970-01-01 m\n\
         -rw-r--r--   1 0     0            0 1970-01-01 t\n\
         /w $ ln m l\n\
         ln: l: File exists\n\
         /w $ mkdir d\n\
         /w $ mv d d/e\n\
         mv: d: Invalid argument\n\
         /w $ mv m l d\n\
         /w $ ls d\n\
         l\n\
         m\n\
         /w $ sort d/m\n\
         10\n\
         2\n\
         3\n\
         /w $ sort -rn d/m\n\
         10\n\
         3\n\
         2\n\
         /w $ cat d/m d/l | sort -n | uniq -c\n\
         \x20     2 2\n\
         \x20     2 3\n\
         \x20     2 10\n\
         /w $ head -n 2 d/m\n\
         3\n\
         10\n\
         /w $ tail -n 1 d/m\n\
         2\n\
         /w $ head -n 1 d/m d/l\n\
         ==> d/m <==\n\
         3\n\
         \n\
         ==> d/l <==\n\
         3\n\
         /w $ echo hi | tee a b\n\
         hi\n\
         /w $ cat b\n\
         hi\n\
         /w $ [ 1 -lt 2\n\
         [: missing ']'\n\
         /w $ test -d /w -a ! -f /w\n\
         /w $ test 1 -eq x\n\
         test: x: integer expected\n\
         /w $ exit\n"
    );
}

/// Symbolic links, and trees that are copied and removed: a link is copied and
/// removed as a link, and what it points to stays (ADR-0085).
#[test]
fn links_and_trees() {
    let names = [
        "init", "sh", "echo", "cat", "ls", "mkdir", "ln", "cp", "rm", "test", "readlink",
    ];
    let paths: Vec<String> = names.iter().map(|n| format!("/bin/{n}")).collect();
    let programs: Vec<(&str, &str)> = paths.iter().map(String::as_str).zip(names).collect();
    let disk = disk(&programs);
    let input = "mkdir /a /a/b\n\
                 echo one > /a/f\n\
                 echo two > /a/b/g\n\
                 ln -s /a/b /a/dir\n\
                 ln -s nothing /a/none\n\
                 ln -s /a/f\n\
                 readlink /a/dir /a/f\n\
                 cat /a/dir/g\n\
                 cd /tmp\n\
                 ls -l /a\n\
                 ls -l /a/dir\n\
                 ls /a/dir\n\
                 test -L /a/dir && test -d /a/dir && echo a link to a folder\n\
                 test -L /a/none && test ! -e /a/none && echo a link to nothing\n\
                 cp /a /c\n\
                 cp -r /a /c\n\
                 ls /c /c/b\n\
                 readlink /c/dir /c/none\n\
                 cp /a/f /c\n\
                 cp /a/f /a/f\n\
                 cat /a/f\n\
                 cp -r /a /a/b\n\
                 ls /a/b/a /a/b/a/b\n\
                 rm -r /a/b/a\n\
                 rm /c\n\
                 rm -r /c /c\n\
                 ls /a/b\n\
                 exit\n";
    let (stop, output) = boot(&disk, input.as_bytes());
    assert_eq!(stop, Stop::Exit(0), "{output}");
    // Only what the commands answer.
    let answers: Vec<&str> = output.lines().filter(|l| !l.contains(" $ ")).collect();
    assert_eq!(
        answers,
        [
            "usage: ln [-s] FROM TO, or ln [-s] FILE... DIRECTORY",
            "/a/b",
            "readlink: /a/f: Invalid argument",
            "two",
            "drwxr-xr-x   2 0     0         2187 1970-01-01 b",
            "lrwxrwxrwx   1 0     0            4 1970-01-01 dir -> /a/b",
            "-rw-r--r--   1 0     0            4 1970-01-01 f",
            "lrwxrwxrwx   1 0     0            7 1970-01-01 none -> nothing",
            "lrwxrwxrwx   1 0     0            4 1970-01-01 /a/dir -> /a/b",
            "g",
            "a link to a folder",
            "a link to nothing",
            "cp: /a: Is a directory",
            "/c:",
            "b",
            "dir",
            "f",
            "none",
            "",
            "/c/b:",
            "g",
            "/a/b",
            "nothing",
            "cp: /a/f and /a/f are the same file",
            "one",
            "cp: /a/b/a cannot go into itself",
            "/a/b/a:",
            "b",
            "dir",
            "f",
            "none",
            "",
            "/a/b/a/b:",
            "g",
            "rm: /c: Is a directory",
            "rm: /c: No such file or directory",
            "g",
        ]
    );
}

/// The language of the shell (ADR-0043): variables, `export`, `$?`, `&&`
/// and `||`, globbing, `for`, `while`, `if`, and commands that go on over
/// several lines.
#[test]
fn the_shell_has_variables_and_control_flow() {
    let names = [
        "init", "sh", "echo", "cat", "cp", "env", "touch", "test", "true", "false",
    ];
    let paths: Vec<String> = names.iter().map(|n| format!("/bin/{n}")).collect();
    let mut programs: Vec<(&str, &str)> = paths.iter().map(String::as_str).zip(names).collect();
    programs.push(("/bin/[", "test"));
    let disk = disk(&programs);
    let input = "X=hello\n\
                 echo $X ${X}s \"$X there\" '$X' \\$X\n\
                 false\n\
                 echo $?\n\
                 true && echo and || echo or\n\
                 false && echo and || echo or\n\
                 ! false && echo not\n\
                 echo /bin/c* /bin/[ef]?? /nothing/*\n\
                 Y='a  b'\n\
                 for w in $Y \"$Y\"; do echo [$w]; done\n\
                 export Y\n\
                 Z=1 env\n\
                 unset Y\n\
                 env\n\
                 for f in /bin/t*\n\
                 do\n\
                 if test -f $f; then echo file $f; else echo not $f; fi\n\
                 done\n\
                 while [ ! -f /stop ]; do echo once; touch /stop; done\n\
                 if [ -d /stop ]\n\
                 then echo dir\n\
                 elif test -f /stop\n\
                 then echo file\n\
                 fi\n\
                 echo 'two\n\
                 lines' # a comment\n\
                 cd\n\
                 echo $PWD\n\
                 ls |\n\
                 fi\n\
                 exit\n";
    let (stop, output) = boot(&disk, input.as_bytes());
    assert_eq!(stop, Stop::Exit(2), "the status of the syntax error");
    assert_eq!(
        output,
        "/ $ X=hello\n\
         / $ echo $X ${X}s \"$X there\" '$X' \\$X\n\
         hello hellos hello there $X $X\n\
         / $ false\n\
         / $ echo $?\n\
         1\n\
         / $ true && echo and || echo or\n\
         and\n\
         / $ false && echo and || echo or\n\
         or\n\
         / $ ! false && echo not\n\
         not\n\
         / $ echo /bin/c* /bin/[ef]?? /nothing/*\n\
         /bin/cat /bin/cp /bin/env /nothing/*\n\
         / $ Y='a  b'\n\
         / $ for w in $Y \"$Y\"; do echo [$w]; done\n\
         [a]\n\
         [b]\n\
         [a b]\n\
         / $ export Y\n\
         / $ Z=1 env\n\
         PATH=/bin\n\
         HOME=/\n\
         Y=a  b\n\
         Z=1\n\
         / $ unset Y\n\
         / $ env\n\
         PATH=/bin\n\
         HOME=/\n\
         / $ for f in /bin/t*\n\
         > do\n\
         > if test -f $f; then echo file $f; else echo not $f; fi\n\
         > done\n\
         file /bin/test\n\
         file /bin/touch\n\
         file /bin/true\n\
         / $ while [ ! -f /stop ]; do echo once; touch /stop; done\n\
         once\n\
         / $ if [ -d /stop ]\n\
         > then echo dir\n\
         > elif test -f /stop\n\
         > then echo file\n\
         > fi\n\
         file\n\
         / $ echo 'two\n\
         > lines' # a comment\n\
         two\n\
         lines\n\
         / $ cd\n\
         / $ echo $PWD\n\
         /\n\
         / $ ls |\n\
         > fi\n\
         sh: syntax error: a command is missing\n\
         / $ exit\n"
    );
}

/// The clock and the times of files (ADR-0044): the machine starts at
/// 2025-12-10 00:00:00 UTC.
#[test]
fn the_clock_dates_files() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/date", "date"),
        ("/bin/sleep", "sleep"),
        ("/bin/touch", "touch"),
        ("/bin/ls", "ls"),
        ("/bin/mkdir", "mkdir"),
    ]);
    let input = "date -r 0\n\
                 date -r 951782400 +%F\n\
                 date +%Y-%m-%d\n\
                 mkdir /w\n\
                 touch /w/a\n\
                 ls -l /w\n\
                 sleep 1 && date +%F\n\
                 date -x\n\
                 exit\n";
    let (stop, output) = boot_at(&disk, input.as_bytes(), 1_765_324_800);
    assert_eq!(stop, Stop::Exit(2), "the status of the last command");
    assert_eq!(
        output,
        "/ $ date -r 0\n\
         Thu Jan  1 00:00:00 UTC 1970\n\
         / $ date -r 951782400 +%F\n\
         2000-02-29\n\
         / $ date +%Y-%m-%d\n\
         2025-12-10\n\
         / $ mkdir /w\n\
         / $ touch /w/a\n\
         / $ ls -l /w\n\
         -rw-r--r--   1 0     0            0 2025-12-10 a\n\
         / $ sleep 1 && date +%F\n\
         2025-12-10\n\
         / $ date -x\n\
         usage: date [-r SECONDS] [+FORMAT]\n\
         / $ exit\n"
    );
}

/// The demo of ternary real numbers (ADR-0104): the sums and errors are those that
/// exact fractions give, and a machine that computes itself is faster.
#[test]
fn sums_compares_the_real_numbers() {
    let (stop, output) = boot(&system_disk(), b"sums 1000\nsums x\nexit\n");
    assert_eq!(stop, Stop::Exit(2), "{output}");
    let rows: Vec<Vec<&str>> = output
        .lines()
        .skip_while(|l| !l.starts_with("float"))
        .take(4)
        .map(|l| l.split_whitespace().collect())
        .collect();
    let texts: Vec<&[&str]> = rows.iter().map(|r| &r[..3]).collect();
    assert_eq!(
        texts,
        [
            ["float", "99.99905", "-0.00095367431640625"],
            ["double", "99.9999999999986", "-1.4068746168049984e-12"],
            ["__tfloat", "99.99999871", "-1.293168570648311788177e-06"],
            [
                "__tdouble",
                "99.99999999999999999542",
                "-4.578729925916610555247e-18"
            ],
        ]
    );
    let times: Vec<u64> = rows.iter().map(|r| r[3].parse().unwrap()).collect();
    assert!(
        10 * times[2] < times[0] && 10 * times[3] < times[1],
        "{times:?}"
    );
    assert!(output.contains("usage: sums [TIMES]"), "{output}");
}

/// Blocks change only the speed (ADR-0056): a session that starts programs,
/// pipes and writes files leaves the same machine whether it runs in blocks
/// or one instruction at a time.
#[test]
fn a_session_in_blocks_is_the_same_session() {
    let disk = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let boot = || {
        let input = b"ls /bin | sort > /tmp/l\nwc /tmp/l\ncat /tmp/l\nexit\n";
        let mut system = System::boot(
            Config { ram_size: RAM },
            &tos::firmware().expect("the firmware"),
            Some(&tos::kernel().expect("the kernel")),
            io::Cursor::new(input.to_vec()),
            Vec::new(),
        )
        .expect("boots");
        let disk = Disk::new(Box::new(io::Cursor::new(disk.clone()))).expect("a disk");
        system.attach_disk(disk);
        system
    };
    let (mut fast, mut slow) = (boot(), boot());
    let a = fast.run(Some(LIMIT)).expect("no host I/O error");
    let b = loop {
        if let Some(stop) = slow.step().expect("no host I/O error") {
            break stop;
        }
        assert!(slow.steps() < LIMIT, "the session did not end");
    };
    assert_eq!((a, fast.steps()), (b, slow.steps()));
    assert_eq!(a, Stop::Exit(0));
    assert!(fast.hart() == slow.hart(), "the state of the hart");
    assert!(
        fast.board().ram.as_slice() == slow.board().ram.as_slice(),
        "RAM"
    );
    assert_eq!(fast.into_output(), slow.into_output());
}

/// Console input typed in parts: each part arrives once the machine has
/// run its number of instructions, as a person types while programs run.
struct Typed {
    parts: Vec<(u64, Vec<u8>)>,
    part: usize,
    at: usize,
    clock: Rc<Cell<u64>>,
}

impl Input for Typed {
    fn next(&mut self, _wait: bool) -> io::Result<Arrival> {
        while self.part < self.parts.len() && self.at == self.parts[self.part].1.len() {
            self.part += 1;
            self.at = 0;
        }
        let Some((when, octets)) = self.parts.get(self.part) else {
            return Ok(Arrival::End);
        };
        if self.clock.get() < *when {
            return Ok(Arrival::NotYet);
        }
        self.at += 1;
        Ok(Arrival::Octet(octets[self.at - 1]))
    }
}

/// Ctrl-C ends the foreground job and not the shell; signals by name; and
/// `SIGPIPE` ends a writer whose reader has gone, silently (ADR-0045).
#[test]
fn ctrl_c_interrupts_the_foreground_job() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/spin", "spin"),
        ("/bin/echo", "echo"),
        ("/bin/kill", "kill"),
        ("/bin/yes", "yes"),
        ("/bin/head", "head"),
    ]);
    let clock = Rc::new(Cell::new(0));
    let input = Typed {
        parts: vec![
            (0, b"spin\n".to_vec()),
            (30_000_000, b"\x03".to_vec()),
            (
                30_000_000,
                b"echo back $?\n\
                  spin &\n\
                  kill -s INT -- -$!\n\
                  wait\n\
                  yes | head -n 2\n\
                  echo $?\n\
                  kill -l | head -n 3\n\
                  kill -NOPE 1\n\
                  exit\n"
                    .to_vec(),
            ),
        ],
        part: 0,
        at: 0,
        clock: Rc::clone(&clock),
    };
    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let config = Config { ram_size: RAM };
    let mut system =
        System::boot(config, &firmware, Some(&kernel), input, Vec::new()).expect("boots");
    system.attach_disk(Disk::new(Box::new(disk.clone())).expect("a disk"));
    let stop = loop {
        if let Some(stop) = system.step().expect("no host I/O error") {
            break stop;
        }
        clock.set(system.steps());
        assert!(system.steps() < LIMIT, "the session did not end");
    };
    let output = String::from_utf8_lossy(&system.into_output()).into_owned();
    let output = output.splitn(3, '\n').nth(2).unwrap_or("").to_owned();
    assert_eq!(stop, Stop::Exit(2), "{output}");
    assert_eq!(
        output,
        "/ $ spin\n\
         ^C\n\
         / $ echo back $?\n\
         back 130\n\
         / $ spin &\n\
         [1] 5\n\
         / $ kill -s INT -- -$!\n\
         [1] signal 2  spin\n\
         / $ wait\n\
         / $ yes | head -n 2\n\
         y\n\
         y\n\
         / $ echo $?\n\
         0\n\
         / $ kill -l | head -n 3\n\
         1) HUP\n\
         2) INT\n\
         3) QUIT\n\
         / $ kill -NOPE 1\n\
         kill: unknown signal\n\
         / $ exit\n"
    );
}

/// Ctrl-Z stops the foreground job, which `jobs`, `bg`, `fg`, `kill` and `wait`
/// then know by its number (ADR-0088).
#[test]
fn ctrl_z_stops_a_job_that_goes_on() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/spin", "spin"),
        ("/bin/cat", "cat"),
        ("/bin/echo", "echo"),
        ("/bin/kill", "kill"),
        ("/bin/sleep", "sleep"),
        ("/bin/true", "true"),
    ]);
    let parts: [(&str, &[u8]); 24] = [
        ("$ ", b"cat\n"),
        ("cat\n", b"one\n"),
        ("\none\n", b"\x1a"),
        ("$ ", b"echo $?; (echo go; spin) | cat\n"),
        ("go\n", b"\x1a"),
        ("$ ", b"sleep 1000 &\n"),
        ("$ ", b"jobs\n"),
        ("$ ", b"bg %2\n"),
        ("$ ", b"kill %2; wait %2; echo $?\n"),
        ("$ ", b"exit\n"),
        ("$ ", b"fg\n"),
        ("cat\n", b"two\n"),
        ("\ntwo\n", b"\x04"),
        ("$ ", b"kill -STOP %3\n"),
        ("$ ", b"jobs\n"),
        ("$ ", b"kill -CONT %3; kill -9 %3; wait $!; echo $?\n"),
        ("$ ", b"cat &\n"),
        ("$ ", b"sleep 1\n"),
        ("$ ", b"kill %1\n"),
        ("$ ", b"fg\n"),
        ("$ ", b"(true; exit 4) & wait $!; echo $?\n"),
        ("$ ", b"nothing; cat\n"),
        ("cat\n", b"\x04"),
        ("$ ", b"exit 6\n"),
    ];
    let (stop, output) = boot_typing(&disk, &parts);
    assert_eq!(stop, Stop::Exit(6), "{output}");
    assert_eq!(
        output,
        "/ $ cat\n\
         one\n\
         one\n\
         ^Z\n\
         [1] stopped  cat\n\
         / $ echo $?; (echo go; spin) | cat\n\
         148\n\
         go\n\
         ^Z\n\
         [2] stopped  (echo go; spin) | cat\n\
         / $ sleep 1000 &\n\
         [3] 9\n\
         / $ jobs\n\
         [1]- stopped  cat\n\
         [2]+ stopped  (echo go; spin) | cat\n\
         [3]  running  sleep 1000\n\
         / $ bg %2\n\
         [2] (echo go; spin) | cat\n\
         / $ kill %2; wait %2; echo $?\n\
         143\n\
         / $ exit\n\
         sh: there are stopped jobs\n\
         / $ fg\n\
         cat\n\
         two\n\
         two\n\
         / $ kill -STOP %3\n\
         [3] stopped  sleep 1000\n\
         / $ jobs\n\
         [3]+ stopped  sleep 1000\n\
         / $ kill -CONT %3; kill -9 %3; wait $!; echo $?\n\
         137\n\
         / $ cat &\n\
         [1] 16\n\
         / $ sleep 1\n\
         [1] stopped  cat\n\
         / $ kill %1\n\
         / $ fg\n\
         cat\n\
         sh: process 16: killed by signal 15\n\
         / $ (true; exit 4) & wait $!; echo $?\n\
         [1] 19\n\
         4\n\
         / $ nothing; cat\n\
         sh: nothing: command not found\n\
         / $ exit 6\n"
    );
}

#[test]
fn stty_shows_and_changes_the_terminal() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/stty", "stty"),
        ("/bin/echo", "echo"),
        ("/bin/fault", "fault"),
    ]);
    let input = "stty\n\
                 stty size\n\
                 stty -echo\n\
                 echo hidden\n\
                 stty echo\n\
                 stty rows 30 cols 100 intr ^x -isig\n\
                 stty -a\n\
                 stty sane\n\
                 stty -a\n\
                 stty bogus\n\
                 stty min\n\
                 stty < /dev/console > /dev/null; stty size < /bin/echo\n\
                 stty -echo | fault\n\
                 echo visible\n\
                 exit\n";
    let (stop, output) = boot(&disk, input.as_bytes());
    assert_eq!(stop, Stop::Exit(0), "the status of the last command");
    assert_eq!(
        output,
        "/ $ stty\n\
         rows 24; columns 80;\n\
         intr = ^C; quit = ^\\; erase = ^?; kill = ^U; eof = ^D; susp = ^Z; min = 1; time = 0;\n\
         icrnl ixon iutf8 opost onlcr isig icanon echo echoe echok iexten -tostop\n\
         / $ stty size\n\
         24 80\n\
         / $ stty -echo\n\
         / $ hidden\n\
         / $ / $ stty rows 30 cols 100 intr ^x -isig\n\
         / $ stty -a\n\
         rows 30; columns 100;\n\
         intr = ^X; quit = ^\\; erase = ^?; kill = ^U; eof = ^D; susp = ^Z; min = 1; time = 0;\n\
         icrnl ixon iutf8 opost onlcr -isig icanon echo echoe echok iexten -tostop\n\
         / $ stty sane\n\
         / $ stty -a\n\
         rows 30; columns 100;\n\
         intr = ^C; quit = ^\\; erase = ^?; kill = ^U; eof = ^D; susp = ^Z; min = 1; time = 0;\n\
         icrnl ixon iutf8 opost onlcr isig icanon echo echoe echok iexten -tostop\n\
         / $ stty bogus\n\
         stty: invalid argument 'bogus'\n\
         / $ stty min\n\
         stty: missing argument to 'min'\n\
         / $ stty < /dev/console > /dev/null; stty size < /bin/echo\n\
         stty: standard input: Not a terminal\n\
         / $ stty -echo | fault\n\
         writing to address 0...\n\
         [kernel] pid 17 (fault): store-page-fault at address 0\n\
         sh: process 17: segmentation fault\n\
         / $ echo visible\n\
         visible\n\
         / $ exit\n"
    );
}

/// The lines "line FROM" to "line TO", each ending in a new line.
fn numbered(from: usize, to: usize) -> String {
    (from..=to)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

#[test]
fn more_shows_a_screen_at_a_time() {
    let text = numbered(1, 40);
    let disk = disk_with(
        &[
            ("/bin/init", "init"),
            ("/bin/sh", "sh"),
            ("/bin/more", "more"),
            ("/bin/echo", "echo"),
            ("/bin/cat", "cat"),
            ("/bin/grep", "grep"),
        ],
        &[("/f", &text)],
    );
    let input = "more /f\n qecho back\n\
                 more /f\n/7\rnq\
                 cat /f | more\nGq\
                 more /f | grep 40\n\
                 exit\n";
    let (stop, output) = boot(&disk, input.as_bytes());
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    // A screen on from the top reaches the end, which stays at the bottom.
    // A search for 7 finds line 7, and n line 17. G goes to the end. The
    // last column is the scroll bar.
    let bar: String = "|".repeat(10) + &"#".repeat(13);
    assert!(
        screen.left[0]
            .lines()
            .zip(bar.chars())
            .all(|(l, c)| l.len() == 80 && l.ends_with(c))
    );
    let text: Vec<String> = screen
        .left
        .iter()
        .map(|s| {
            s.lines()
                .map(|l| if l.len() == 80 { l[..79].trim_end() } else { l })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect();
    assert_eq!(
        text,
        [
            format!("{} /f (END)", numbered(18, 40)),
            format!("{} /f --More-- (97%)", numbered(17, 39)),
            format!("{} stdin (END)", numbered(18, 40)),
        ]
    );
    assert_eq!(
        screen.text(),
        "/ $ more /f\n\
         / $ echo back\n\
         back\n\
         / $ more /f\n\
         / $ cat /f | more\n\
         / $ more /f | grep 40\n\
         line 40\n\
         / $ exit"
    );
}

/// Boots the system on `disk` and types `parts`, each `(marker, keys)`,
/// as `AtMarkers` does; returns how the machine stopped and what it wrote
/// after the kernel's two lines.
fn boot_typing(disk: &SharedDisk, parts: &[(&str, &[u8])]) -> (Stop, String) {
    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let output = SharedOutput::default();
    let (input, clock) = AtMarkers::new(parts, &output);
    let config = Config { ram_size: RAM };
    let mut system =
        System::boot(config, &firmware, Some(&kernel), input, output.clone()).expect("boots");
    system.attach_disk(Disk::new(Box::new(disk.clone())).expect("a disk"));
    let stop = loop {
        let stop = system
            .run(Some(system.steps() + 10_000))
            .expect("no host I/O error");
        clock.set(system.steps());
        if stop != Stop::StepLimit || system.steps() >= LIMIT {
            break stop;
        }
    };
    let text = String::from_utf8_lossy(&output.0.borrow()).into_owned();
    (stop, text.splitn(3, '\n').nth(2).unwrap_or("").to_owned())
}

/// Boots as `boot_typing` does, typing each of `lines` at a prompt.
fn boot_at_prompts(disk: &SharedDisk, lines: &[&[u8]]) -> (Stop, String) {
    let parts: Vec<(&str, &[u8])> = lines.iter().map(|l| ("$ ", *l)).collect();
    boot_typing(disk, &parts)
}

#[test]
fn the_shell_edits_lines() {
    let disk = disk_with(
        &[
            ("/bin/init", "init"),
            ("/bin/sh", "sh"),
            ("/bin/echo", "echo"),
            ("/bin/cat", "cat"),
        ],
        &[("/f", "hello\n")],
    );
    // Up recalls a line; Backspace erases; Tab completes a path, then a
    // command, and lists the names it cannot choose between; Ctrl-U
    // empties the line; Ctrl-C drops it; Left, Home, End and Right move;
    // Up three times and Down once come back to the line before last.
    let lines: [&[u8]; 11] = [
        b"echo one\n",
        b"\x1b[A\n",
        b"echx\x7fo two\n",
        b"/bin/ca\t/f\n",
        b"ec\thi\n",
        // Tab shows the prompt again, after the names.
        b"/bin/\t",
        b"\x15echo x\n",
        b"abc\x03",
        b"echo 3\x1b[D2\x1b[H\x1b[F\x1b[D\x1b[C4\n",
        b"\x1b[A\x1b[A\x1b[A\x1b[B\n",
        b"exit\n",
    ];
    let (stop, output) = boot_at_prompts(&disk, &lines);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(40, 80);
    screen.play(&output);
    assert_eq!(
        screen.text(),
        "/ $ echo one\n\
         one\n\
         / $ echo one\n\
         one\n\
         / $ echo two\n\
         two\n\
         / $ /bin/cat /f\n\
         hello\n\
         / $ echo hi\n\
         hi\n\
         / $ /bin/\n\
         /bin/cat  /bin/echo  /bin/init  /bin/sh\n\
         / $ echo x\n\
         x\n\
         / $ abc^C\n\
         / $ echo 234\n\
         234\n\
         / $ echo x\n\
         x\n\
         / $ exit"
    );
}

#[test]
fn edit_edits_and_saves_a_file() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/edit", "edit"),
        ("/bin/cat", "cat"),
        ("/bin/ls", "ls"),
    ]);
    // Write two lines, go up and to the end, add "!", save and quit. Then find
    // "sec", cut its line and quit: nothing is asked, the file is as it was, and
    // the change is there when it opens again, where it is undone to the start,
    // done again and saved.
    let parts: [(&str, &[u8]); 12] = [
        ("$ ", b"edit /n\n"),
        ("?25h", b"hello world\rsecond\x1b[A\x1b[F!\x13\x11"),
        ("$ ", b"cat /n\n"),
        ("$ ", b"edit /n\n"),
        ("?25h", b"\x06sec\r\x1b\x0b\x11"),
        ("$ ", b"cat /n\n"),
        ("$ ", b"ls -a /home/.edit\n"),
        ("$ ", b"edit /n\n"),
        ("?25h", b"top \x1bz\x1bZ\x13\x11"),
        ("$ ", b"cat /n\n"),
        ("$ ", b"ls /home/.edit\n"),
        ("$ ", b"exit\n"),
    ];
    let (stop, output) = boot_typing(&disk, &parts);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    let left = |name: &str, text: &str, blank: usize, message: &str, place: &str| {
        let last = format!("  {message:<44}{place:>32}");
        format!(
            " edit: /n{name}\n{text}{}{}",
            "\n".repeat(blank),
            last.trim_end()
        )
    };
    assert_eq!(
        screen.left,
        [
            left(
                "",
                "hello world!\nsecond",
                21,
                "Saved 2 lines",
                "line 1 of 2, column 13"
            ),
            left(
                " (not saved)",
                "hello world!",
                22,
                "",
                "line 1 of 1, column 13"
            ),
            left(
                "",
                "top hello world!",
                22,
                "Saved 1 line",
                "line 1 of 1, column 5"
            ),
        ]
    );
    assert_eq!(
        screen.text(),
        "/ $ edit /n\n\
         / $ cat /n\n\
         hello world!\n\
         second\n\
         / $ edit /n\n\
         / $ cat /n\n\
         hello world!\n\
         second\n\
         / $ ls -a /home/.edit\n\
         .\n\
         ..\n\
         1.from\n\
         1.text\n\
         / $ edit /n\n\
         / $ cat /n\n\
         top hello world!\n\
         / $ ls /home/.edit\n\
         / $ exit"
    );
}

#[test]
fn calc_shows_ternary() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/calc", "calc"),
    ]);
    let parts: [(&str, &[u8]); 3] = [
        ("$ ", b"calc\n"),
        ("?25h", b"7/0\r0t1T0+0h1Z\r12*3\r\t\t\t\x1b[A\r*2\r\x1bq"),
        ("$ ", b"exit\n"),
    ];
    let (stop, output) = boot_typing(&disk, &parts);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    // 36 = `0t1100` = `0h19`; `0t1T0` + `0h1Z` = 6 + 26 = 32. A division
    // by zero is reported and left out of the history. Three tabs go past the
    // trits and the bases to the history, Up selects the line before the last,
    // and Enter puts its expression back in the field:
    // 0t1T0+0h1Z*2 = 6 + 26 × 2 = 58 = `0t1T011` = `0h24`.
    assert_eq!(screen.left.len(), 1);
    let lines: Vec<&str> = screen.left[0].lines().map(str::trim).collect();
    let trits = lines[5].split_once("  ").expect("the trits and the digits");
    assert_eq!(lines[3..5], ["0t1T0+0h1Z*2", "58"]);
    assert_eq!((trits.0, trits.1.trim()), ("000 0+- 0++", "0h24"));
    assert_eq!(
        lines[9..],
        ["0t1T0+0h1Z = 32", "12*3 = 36", "0t1T0+0h1Z*2 = 58"]
    );
}

/// The Trit Inspector in a terminal (ADR-0066): a number typed in base 27, one
/// that does not fit, and the trits by their keys.
#[test]
fn trits_shows_a_word() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/trits", "trits"),
    ]);
    // Escape does not empty a field here: what is in it is deleted.
    let parts: [(&str, &[u8]); 5] = [
        ("$ ", b"trits\n"),
        ("?25h", b"\x7f\x7f3812798742493\x7f4\x1bq"),
        ("$ ", b"trits\n"),
        ("?25h", b"\t\x7f\x7f1Z\t\t\t+\x1b[D-\x1bq"),
        ("$ ", b"exit\n"),
    ];
    let (stop, output) = boot_typing(&disk, &parts);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    let lines = |i: usize| -> Vec<&str> { screen.left[i].lines().map(str::trim).collect() };
    // The largest word, and then one more: the number stays, and says why.
    let full = lines(0);
    assert_eq!(full[1], "381279874249");
    assert_eq!(full[3], "Decimal  3812798742494");
    assert_eq!(full.last(), Some(&"a word holds 27 trits"));
    // 26 = `0h1Z` = `0t100T`. Plus at its lowest trit, then minus at the next:
    // `0t10T1` = 25 = `0h1Y`.
    let typed = lines(1);
    assert_eq!(
        [typed[1], typed[3], typed[4]],
        ["25", "Decimal  25", "Base 27  1Y"]
    );
    assert!(typed[7].ends_with("000 00+ 0-+"), "{typed:?}");
    assert_eq!(typed.last(), Some(&"t1 is worth 3^1 = 3"));
}

/// The table, the tabs and the choice from a list in a terminal (ADR-0059).
#[test]
fn gallery_shows_every_control() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/gallery", "gallery"),
    ]);
    // Rows and columns of a click are counted from 1.
    let click =
        |row: usize, column: usize| format!("\x1b[<0;{column};{row}M\x1b[<0;{column};{row}m");
    // Fields: a name; a choice, where q does nothing; and another, which a
    // click outside, on the tab of the table, only takes away.
    let fields = format!(
        "\x1b[C\tAda\t\r\x1b[Bq\r\r{}\x1b[Z\x1b[Z\x1bq",
        click(6, 41)
    );
    // The table: a click on a title turns the lines around. Then a button.
    let table = format!("\x1b[C\x1b[C\t{}\x1b[B\x1b[B\x1bq", click(8, 17));
    let parts: [(&str, &[u8]); 6] = [
        ("$ ", b"gallery\n"),
        ("Disabled", fields.as_bytes()),
        ("$ ", b"gallery\n"),
        ("Disabled", table.as_bytes()),
        ("$ ", b"gallery\n"),
        ("Disabled", b"\t\t\r\x1bq"),
    ];
    let (stop, output) = boot_typing(&disk, &parts);
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    // The text inside the window, from its first line of controls on.
    let inside = |i: usize| -> Vec<String> {
        screen.left[i]
            .lines()
            .skip(7)
            .map(|l| l.trim_matches([' ', '|', '+', '-']).trim_end().to_owned())
            .filter(|l| !l.is_empty())
            .collect()
    };
    assert_eq!(screen.left.len(), 3);
    assert_eq!(
        inside(0),
        [
            "Name      Ada",
            "Trit      zero                   v",
            "[x] Balanced",
            "a trit of zero"
        ]
    );
    let lines = inside(1);
    assert_eq!(
        lines[..3],
        [
            "Power of 3 v         Decimal           Ternary",
            "12                    531441   0t1000000000000 #",
            "11                    177147    0t100000000000 #",
        ]
    );
    assert_eq!(lines.len(), 9);
    assert_eq!(
        inside(2),
        [
            "[ Default ]  [ Primary ]",
            "[ Danger ]  [ Disabled ]",
            "pressed: Primary"
        ]
    );
}

#[test]
fn snake_plays_until_it_hits_the_wall() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/snake", "snake"),
    ]);
    let parts: [(&str, &[u8]); 4] = [
        ("$ ", b"snake -s 1\n"),
        ("@", b"\x1b[B"),
        ("Game over", b"q"),
        ("$ ", b"exit\n"),
    ];
    let (stop, output) = boot_typing(&disk, &parts);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    // The snake starts in the middle going right, turns down, and hits the
    // bottom wall: its head is on the last row of the field, its body above.
    assert_eq!(screen.left.len(), 1);
    let lines: Vec<&str> = screen.left[0].lines().collect();
    assert_eq!(lines[0], " snake  score 0");
    // An alert in the middle asks whether to play again; q chooses Quit.
    let alert = [
        "+----- Game over -----+",
        "|      0 points       |",
        "|                     |",
        "| [ Again ]  [ Quit ] |",
        "+---------------------+",
    ];
    for (i, row) in alert.iter().enumerate() {
        assert_eq!(&lines[9 + i][28..51], *row, "{lines:?}");
    }
    assert_eq!(lines[20].find('o'), Some(40));
    assert_eq!(lines[21].find('o'), Some(40));
    assert_eq!(lines[22].find('@'), Some(40));
    assert_eq!(lines[23].len(), 80);
}

#[test]
fn clear_clears_the_screen() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/clear", "clear"),
        ("/bin/echo", "echo"),
    ]);
    let (stop, output) = boot(&disk, b"echo before\nclear\necho after\nexit\n");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    assert_eq!(screen.text(), "/ $ echo after\nafter\n/ $ exit");
}

/// What the last line of a window of `files` says happened.
fn said(screen: &str) -> &str {
    let last = screen.lines().last().unwrap_or("").trim();
    last.split("  ").next().unwrap_or("")
}

#[test]
fn files_browses_opens_renames_and_deletes() {
    let disk = disk_with(
        &[
            ("/bin/init", "init"),
            ("/bin/sh", "sh"),
            ("/bin/files", "files"),
            ("/bin/more", "more"),
            ("/bin/ls", "ls"),
        ],
        &[("/f", "hello\n"), ("/g", "world\n")],
    );
    // Keep the names with f, and show f with more. Rename it k, show all
    // the names, keep those with k, and delete k. The screen sends only
    // the cells that change, so each marker is text drawn in one piece.
    let parts: [(&str, &[u8]); 15] = [
        ("$ ", b"files /\n"),
        (" files: /", b"\x1bf"),
        ("Search", b"f\r"),
        ("\"f\")", b"\r"),
        ("(END)", b"q"),
        (" files: /", b"\x1br\x15k\r"),
        ("Renamed", b"\x1bf"),
        ("Search", b"\x15\r"),
        ("bin/", b"\x1bf"),
        ("Search", b"k\r"),
        ("\"k\")", b"\x1bd"),
        ("Moved", b"\x1bq"),
        ("$ ", b"ls /\nfiles /bin\n"),
        (" files: /bin", b"\x1b4\x1bq"),
        ("$ ", b"exit\n"),
    ];
    let (stop, output) = boot_typing(&disk, &parts);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    // files leaves the screen to more, and at the end. more showed f; files
    // showed the names with k, none after k was deleted.
    assert_eq!(screen.left.len(), 4, "{:?}", screen.left);
    let more: Vec<&str> = screen.left[1].lines().collect();
    assert!(more[0].starts_with("hello "), "{more:?}");
    assert_eq!(more[23], " f (END)");
    let last: Vec<&str> = screen.left[2].lines().collect();
    assert_eq!(last[0], " files: / (names with \"k\")");
    // The table has no lines left under its titles, nor the Inspector a name.
    assert!(last[1].starts_with("Name ^ "), "{last:?}");
    assert!(last[1].ends_with("Nothing selected"), "{last:?}");
    assert_eq!(last[3].trim(), "Nothing here");
    assert!(last[23].ends_with(" 0 items"), "{last:?}");
    assert_eq!(said(&screen.left[2]), "Moved k to the Bin");
    assert_eq!(
        screen.text(),
        "/ $ files /\n\
         / $ ls /\n\
         bin\n\
         dev\n\
         g\n\
         home\n\
         lib\n\
         tmp\n\
         / $ files /bin\n\
         / $ exit"
    );
    // Alt 4 sorts by size: .. is still on top, and the sizes go up.
    let lines: Vec<&str> = screen.left[3].lines().collect();
    assert!(
        lines[1].starts_with("Name                          Size ^"),
        "{lines:?}"
    );
    assert!(lines[2].starts_with("../"), "{lines:?}");
    let sizes: Vec<u32> = lines[3..8]
        .iter()
        .map(|l| l[27..36].trim().parse().expect("a size"))
        .collect();
    assert!(sizes.is_sorted() && sizes[0] > 0, "{sizes:?}");
}

/// `files` in columns (ADR-0062): Alt 1 shows them, Left and Right go between
/// them, those that do not fit leave at the left, and Enter opens a file.
#[test]
fn files_shows_folders_in_columns() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/files", "files"),
        ("/bin/mkdir", "mkdir"),
    ]);
    let make = "mkdir /a\nmkdir /a/b\nmkdir /a/b/c\necho z > /a/b/c/zed\necho y > /a/why\n";
    let last = |keys: &[u8]| {
        let start = format!("{make}files /a/b/c\n");
        let parts = [("$ ", start.as_bytes()), ("zed", keys), ("$ ", b"exit\n")];
        let (stop, output) = boot_typing(&disk, &parts);
        assert_eq!(stop, Stop::Exit(0), "{output}");
        let mut screen = screen::Screen::new(24, 80);
        screen.play(&output);
        screen.left[0]
            .lines()
            .take(4)
            .map(|l| l[..l.len().min(44)].trim_end().to_owned())
            .collect::<Vec<_>>()
    };
    // Two columns fit: /a/b, and /a/b/c with its file selected.
    assert_eq!(
        last(b"\x1b1\x1bq")[..2],
        [
            " files: /a/b/c",
            "c/                   |zed                  |"
        ]
    );
    // Left twice: /a, where b is selected, and what is in b.
    let two = last(b"\x1b1\x1b[D\x1b[D\x1bq");
    assert_eq!(
        two[..2],
        [" files: /a", "b/                   |c/                   |"]
    );
    assert_eq!(two[2], "why                  |                     |");
}

/// The Bin and Undo in `files` (ADR-0068): a full folder goes there and comes
/// back, by Undo and by Put Back; and only emptying the Bin asks.
#[test]
fn files_undoes_and_empties_the_bin() {
    let disk = disk(&[
        ("/bin/init", "init"),
        ("/bin/sh", "sh"),
        ("/bin/files", "files"),
        ("/bin/mkdir", "mkdir"),
        ("/bin/ls", "ls"),
        ("/bin/cat", "cat"),
        ("/bin/echo", "echo"),
    ]);
    let make = "mkdir /a\nmkdir /a/sub\necho deep > /a/sub/g\necho top > /a/z\n";
    let keys = [
        // sub and z go to the Bin; z comes back, then goes again.
        "\x1b[B\x1b[3~\x1b[F\x1b[3~\x1bz\x1bZ",
        // In the Bin, sub is put back.
        "\x1bb\x1b[B\x1bp",
        // z is all that is left; not emptied, and then emptied.
        "\x1bBc\x1bBe\x1bq",
    ];
    let start = format!("{make}files /a\n");
    let typed = keys.concat();
    let parts: [(&str, &[u8]); 3] = [
        ("$ ", start.as_bytes()),
        (" files: /a", typed.as_bytes()),
        (
            "$ ",
            b"ls /a\ncat /a/sub/g\nls /home/.bin/files\nls /home/.bin/from\nexit\n",
        ),
    ];
    let (stop, output) = boot_typing(&disk, &parts);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    assert_eq!(said(&screen.left[0]), "The Bin is empty");
    for word in ["Undone:", "again:", "back"] {
        assert!(output.contains(word), "{word}: {output}");
    }
    let text = screen.text();
    assert!(
        text.ends_with(
            "/ $ ls /a\nsub\n/ $ cat /a/sub/g\ndeep\n\
             / $ ls /home/.bin/files\n/ $ ls /home/.bin/from\n/ $ exit"
        ),
        "{text}"
    );
}

/// On a full disk there is no room to keep where a file was, so `files` asks
/// whether to delete it for good (ADR-0068).
#[test]
fn files_deletes_on_a_full_disk() {
    let big = "x".repeat(900_000);
    let disk = disk_with(
        &[
            ("/bin/init", "init"),
            ("/bin/sh", "sh"),
            ("/bin/files", "files"),
            ("/bin/cat", "cat"),
            ("/bin/ls", "ls"),
        ],
        &[("/a", &big)],
    );
    let parts: [(&str, &[u8]); 5] = [
        ("$ ", b"cat /a > /more\n"),
        ("$ ", b"files /\n"),
        (" files: /", b"mo\x1b[3~"),
        ("full", b"d\x1bq"),
        ("$ ", b"ls /\nexit\n"),
    ];
    let (stop, output) = boot_typing(&disk, &parts);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    assert_eq!(said(&screen.left[0]), "Deleted more");
    let text = screen.text();
    let ls = text.find("/ $ ls /\n").expect("ls ran");
    assert!(!text[ls..].contains("more"), "{text}");
}

/// Cut, Copy and Paste in `files` (ADR-0062): files and folders, a name that
/// is taken, a folder into itself, and a disk that fills up.
#[test]
fn files_moves_and_copies() {
    let big = "x".repeat(900_000);
    let disk = disk_with(
        &[
            ("/bin/init", "init"),
            ("/bin/sh", "sh"),
            ("/bin/files", "files"),
            ("/bin/mkdir", "mkdir"),
            ("/bin/ls", "ls"),
            ("/bin/cat", "cat"),
            ("/bin/echo", "echo"),
        ],
        &[("/z", &big)],
    );
    let (up, down, home, end) = ("\x1b[A", "\x1b[B", "\x1b[H", "\x1b[F");
    let (x, c, v, q) = ("\x1bx", "\x1bc", "\x1bv", "\x1bq");
    let make = "mkdir /a\nmkdir /b\nmkdir /a/sub\necho hello > /a/f\necho deep > /a/sub/g\n";
    // Move /a/f to /b: the root shows a, b, bin, dev, tmp and z. A letter finds
    // the first name that starts with it, b, and not bin.
    let first = format!("{end}{x}{home}\rb\r{v}{q}");
    // Copy a into b, then a into itself, which is refused; and make a folder.
    let second = format!("{home}{c}{down}\r{v}{home}\r{up}{c}\r{v}\x1bnnew\r{q}");
    // Move another f over the one in b, which goes to the Bin.
    let third = format!("{end}{x}{home}\r{down}\r{v}{q}");
    // There is no room for another z, in b, after b/a.
    let fourth = format!("{end}{c}{home}BI{home}B\r{v}{q}");
    let parts = [
        ("$ ", format!("{make}files /a\n").into_bytes()),
        ("files: /a", first.into_bytes()),
        ("$ ", b"files /\n".to_vec()),
        ("files: /", second.into_bytes()),
        ("$ ", b"echo again > /a/f\nfiles /a\n".to_vec()),
        ("files: /a", third.into_bytes()),
        ("$ ", b"cat /b/f\nfiles /\n".to_vec()),
        ("files: /", fourth.into_bytes()),
        ("$ ", b"ls /a\nls -a /b\ncat /b/a/sub/g\nexit\n".to_vec()),
    ];
    let parts: Vec<(&str, &[u8])> = parts.iter().map(|(m, k)| (*m, k.as_slice())).collect();
    let (stop, output) = boot_typing(&disk, &parts);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    let said: Vec<&str> = screen.left.iter().map(|s| said(s)).collect();
    assert_eq!(said[0], "Moved f to /b");
    assert_eq!(said[1], "Renamed New Folder to new");
    assert_eq!(said[2], "Moved f to /b; the one there is in the Bin");
    assert!(said[3].contains("No space left"), "{said:?}");
    assert!(
        output.contains("go into itself"),
        "a was copied into itself"
    );
    let text = screen.text();
    assert!(text.contains("/ $ cat /b/f\nagain\n"), "{text}");
    assert!(
        text.ends_with(
            "/ $ ls /a\nnew\nsub\n/ $ ls -a /b\n.\n..\na\nf\n/ $ cat /b/a/sub/g\ndeep\n/ $ exit"
        ),
        "{text}"
    );
}

/// `profile` finds the function where a program spends its time (ADR-0121), by the
/// names that are on the system disk.
#[test]
fn profile_names_the_functions() {
    let (stop, output) = boot(
        &system_disk(),
        b"profile -n 3 awk 'BEGIN { while (i < 20000) i++ }'\nprofile none\nexit\n",
    );
    assert!(matches!(stop, Stop::Exit(_)), "{output}");
    let samples: Vec<&str> = output
        .lines()
        .skip_while(|l| !l.ends_with(" samples"))
        .collect();
    let count: i64 = samples[0].split(' ').next().unwrap().parse().unwrap();
    assert!(count > 20, "{output}");
    for line in &samples[1..4] {
        let fields: Vec<&str> = line.split_whitespace().collect();
        assert!(fields[0].ends_with('%') && fields.len() == 4, "{output}");
        assert!(["awk", "libc", "libtobjc"].contains(&fields[2]), "{output}");
        assert_ne!(fields[3], "?", "{output}");
    }
    assert!(output.contains("profile: none: No such file"), "{output}");
}
