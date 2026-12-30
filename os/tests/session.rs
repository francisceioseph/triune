//! `init`, `login`, `su`, `passwd` and `halt` (ADR-0093): what `/etc/inittab`
//! says, who may come in, and how the machine stops.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::Cursor;
use std::rc::Rc;

use tos::mkfs::Fs;
use tvm::device::{Arrival, Disk, Input};
use tvm::machine::{Config, Stop};
use tvm::platform::System;

const RAM: usize = 6_377_292;

/// Instructions that a dialog may take.
const LIMIT: u64 = 2_000_000_000;

/// The programs on the disk.
const PROGRAMS: [&str; 24] = [
    "init", "login", "sh", "su", "passwd", "halt", "id", "cat", "ps", "sleep", "chmod", "echo",
    "kill", "stty", "ls", "useradd", "usermod", "userdel", "groupadd", "groupdel", "rm", "grep",
    "cut", "chown",
];

const PASSWD: &str = "root:x:0:0::/:/bin/sh\nme:x:1000:1000::/home:/bin/sh\n\
                      new::1001:1001::/none:\nout:*:1002:1002::/:/bin/sh\n";

/// Console input, which arrives when the test types it.
#[derive(Clone, Default)]
struct Typed(Rc<RefCell<VecDeque<u8>>>);

impl Input for Typed {
    fn next(&mut self, _wait: bool) -> std::io::Result<Arrival> {
        let next = self.0.borrow_mut().pop_front();
        Ok(next.map_or(Arrival::NotYet, Arrival::Octet))
    }
}

/// Boots a machine whose `/etc` has `files`, and answers: each pair is what to
/// wait for, after what the last answer brought, and what to type. Returns the
/// status that the machine stops with, and all that it wrote.
fn talk(files: &[(&str, &str)], dialog: &[(&str, &str)]) -> (u8, String) {
    let mut fs = Fs::new(2500, 200);
    fs.add_device("/dev/console", 1).unwrap();
    fs.add_device("/dev/null", 4).unwrap();
    fs.add_device("/dev/processes", 8).unwrap();
    tos::add_terminals(&mut fs).unwrap();
    tos::add_libraries(&mut fs).unwrap();
    fs.mkdir("/tmp").unwrap();
    let home = fs.mkdir("/home").unwrap();
    fs.set_owner(home, 1000, 1000);
    for name in PROGRAMS {
        let exec = tos::program(name).unwrap_or_else(|e| panic!("{name}: {}", e.join("\n")));
        let file = fs.add_file(&format!("/bin/{name}"), &exec.to_octets());
        if name == "su" || name == "passwd" {
            fs.set_mode(file.unwrap(), 0o4755);
        }
    }
    for (name, text) in files {
        let file = fs.add_file(&format!("/etc/{name}"), text.as_bytes());
        if *name == "shadow" {
            fs.set_mode(file.unwrap(), 0o600);
        }
    }
    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let typed = Typed::default();
    let config = Config { ram_size: RAM };
    let mut system =
        System::boot(config, &firmware, Some(&kernel), typed.clone(), Vec::new()).expect("boots");
    let disk = Cursor::new(fs.image().unwrap());
    system.attach_disk(Disk::new(Box::new(disk)).expect("a disk"));
    let mut seen = 0;
    let mut answers = dialog.iter();
    let mut next = answers.next();
    loop {
        let stop = system
            .run(Some(system.steps() + 100_000))
            .expect("no host I/O error");
        let output = system.board().console.output();
        let text = String::from_utf8_lossy(&output[seen..]).into_owned();
        if let Stop::Exit(status) = stop {
            let all = String::from_utf8_lossy(&output).replace("\r\n", "\n");
            assert!(next.is_none(), "it stopped before {next:?}:\n{all}");
            let (_, session) = all.split_once(" blocks\n").expect("the kernel's lines");
            return (status, session.to_owned());
        }
        if let Some((wanted, answer)) = next
            && let Some(at) = text.find(wanted)
        {
            seen += at + wanted.len();
            typed.0.borrow_mut().extend(answer.as_bytes());
            next = answers.next();
        }
        assert!(
            stop == Stop::StepLimit && system.steps() < LIMIT,
            "{stop:?}, waiting for {next:?} after:\n{}",
            String::from_utf8_lossy(&system.board().console.output())
        );
    }
}

const AGAIN: &str = "console::respawn:/bin/login\n";

/// Names, passwords, and what is wrong with them; and a session after another.
#[test]
fn who_may_come_in() {
    // The password is "trits", as `openssl passwd -5` writes it.
    let shadow = "root:HASH:::::::\nme:HASH:::::::\n"
        .replace("HASH", "$5$abc$MgCFjs1kGajAZRhstCAOA2IPJC/R5SawYlNprXFOrn2");
    let files = [
        ("inittab", AGAIN),
        ("passwd", PASSWD),
        ("shadow", &shadow),
        ("motd", "Welcome.\n"),
    ];
    let (status, output) = talk(
        &files,
        &[
            ("login: ", "\n"),
            ("login: ", "me\n"),
            ("Password: ", "bits\n"),
            ("login: ", "nobody\n"),
            ("Password: ", "trits\n"),
            ("login: ", "out\n"),
            ("Password: ", "*\n"),
            // The keyboard ends nothing here.
            ("login: ", "\x03me\n"),
            ("Password: ", "trits\n"),
            ("$ ", "id\n"),
            ("$ ", "stty raw -echo; exit 3\n"),
            // Two letters go, of one column and of two (ADR-0096).
            ("login: ", "neé日\x7f\x7fw\n"),
            ("$ ", "id -un\n"),
            ("$ ", "exit\n"),
            ("login: ", "root\n"),
            ("Password: ", "trits\n"),
            ("$ ", "halt\n"),
        ],
    );
    assert_eq!(output, include_str!("session/who_may_come_in.out"));
    assert_eq!(status, 0);
}

/// `passwd` and `su`, and the modes that keep the passwords.
#[test]
fn passwords_change() {
    let files = [
        ("autologin", "me\n"),
        ("inittab", "console::last:/bin/login -a\n"),
        ("passwd", PASSWD),
        ("shadow", "root::::::::\nme::::::::\nmeme:left:::::::\n"),
    ];
    let (status, output) = talk(
        &files,
        &[
            (
                "$ ",
                "cat /etc/shadow; echo x > /etc/passwd; halt; passwd root; passwd -d me\n",
            ),
            ("$ ", "passwd\n"),
            ("New password: ", "one\n"),
            ("again: ", "two\n"),
            ("$ ", "passwd\n"),
            ("New password: ", "one\n"),
            ("again: ", "one\n"),
            ("$ ", "passwd\n"),
            ("Old password: ", "two\n"),
            // The first one does not serve any more.
            ("$ ", "passwd\n"),
            ("Old password: ", "one\n"),
            ("New password: ", "a longer one, with blanks: 27\n"),
            ("again: ", "a longer one, with blanks: 27\n"),
            ("$ ", "su me -c 'echo in'\n"),
            ("Password: ", "a longer one, with blanks: 27\n"),
            ("$ ", "su me -c 'echo in'\n"),
            ("Password: ", "one\n"),
            ("$ ", "su out\n"),
            ("Password: ", "\n"),
            // root needs no password, and gives one to itself.
            ("$ ", "su\n"),
            ("$ ", "su me -c 'id -un'; passwd\n"),
            ("New password: ", "secret\n"),
            ("again: ", "secret\n"),
            ("$ ", "passwd -d me; exit\n"),
            ("$ ", "su -c 'cat /etc/shadow'\n"),
            ("Password: ", "secret\n"),
            ("$ ", "exit 5\n"),
        ],
    );
    // The salt comes from the clock.
    let at = output.find("root:$5$rounds=1000$").expect("a password");
    let end = at + output[at..].find(":::").expect("the other fields");
    let output = format!("{}root:HASH{}", &output[..at], &output[end..]);
    assert_eq!(output, include_str!("session/passwords_change.out"));
    assert_eq!(status, 5);
}

/// The actions of `/etc/inittab`, its mistakes, and processes that outlive
/// their parents.
#[test]
fn what_the_table_says() {
    let table = "# a comment\n\n\
                 ::sysinit:/bin/sleep 1\n\
                 ::sysinit:/bin/echo first\n\
                 ::once:/bin/sh /etc/service\n\
                 ::never:/bin/echo no\n\
                 ::once\n\
                 ::once:\n\
                 ::once:/bin/nothing\n\
                 ::respawn:/bin/sleep 4\n\
                 ::respawn:/bin/echo soon over\n\
                 console::last:/bin/sh\n";
    let service = "ps -o tty= -p $$; (sleep 1; echo orphan) & echo service\n";
    // `ps` looks when the orphan is gone, and more than a second before or after a
    // program of the table starts again.
    let (status, output) = talk(
        &[("inittab", table), ("service", service)],
        &[
            ("$ ", "sleep 4; ps -A -o pid,ppid,sid,tty,s,comm\n"),
            ("$ ", "kill -9 $$\n"),
        ],
    );
    // The service and the program that starts again run at once: either may be first.
    let output = output.replace("\n?\nsoon over\n", "\nsoon over\n?\n");
    assert_eq!(output, include_str!("session/what_the_table_says.out"));
    assert_eq!(status, 137);
}

/// The machine stops though one process is stopped and another does not want
/// to end.
#[test]
fn everybody_ends() {
    let (status, output) = talk(
        &[],
        &[
            (
                "$ ",
                "sh -c 'trap \"echo later\" TERM; while :; do sleep 5; done' &\n",
            ),
            ("$ ", "sleep 100 &\n"),
            ("$ ", "kill -STOP $!; sleep 1; ps -A -o s,comm\n"),
            ("$ ", "halt\n"),
        ],
    );
    // Both shells start programs at about the same time, and either may be first.
    let output = output
        .replace("process 6:", "process 5:")
        .replace("process 7:", "process 5:");
    assert_eq!(output, include_str!("session/everybody_ends.out"));
    assert_eq!(status, 0);
}

/// Two people share a machine (ADR-0125): the first who asks chooses the password of
/// `root`, and nobody becomes `root` without it; the console belongs to who is there.
#[test]
fn two_people() {
    let files = [
        ("inittab", AGAIN),
        ("passwd", PASSWD),
        ("shadow", "root:!:::::::\nme::::::::\n"),
        (
            "group",
            "root::0:\nme::1000:\nnew::1001:\nboth::50:me,new\n",
        ),
    ];
    let (status, output) = talk(
        &files,
        &[
            ("login: ", "me\n"),
            ("$ ", "id; id -Gn; id new; su\n"),
            ("New password: ", "\n"),
            ("$ ", "su\n"),
            ("New password: ", "secret\n"),
            ("again: ", "secret\n"),
            ("$ ", "id; ls -l /dev/console; exit\n"),
            ("$ ", "su\n"),
            ("Password: ", "wrong\n"),
            ("$ ", "passwd root\n"),
            // What stays behind neither hears nor speaks at the next session.
            (
                "$ ",
                "(sleep 2; read x; echo \"heard $x\"; cat) <&0 & exit\n",
            ),
            ("login: ", "new\n"),
            ("$ ", "id; ls -l /dev/console; sleep 3; echo typed\n"),
            ("typed\n", "x\n"),
            ("$ ", "su -c halt\n"),
            ("Password: ", "secret\n"),
        ],
    );
    assert_eq!(output, include_str!("session/two_people.out"));
    assert_eq!(status, 0);
}

/// `useradd`, `usermod`, `userdel`, `groupadd` and `groupdel` (ADR-0125): what they
/// write, what they refuse, and the lines that they do not know.
#[test]
fn accounts() {
    let files = [
        ("passwd", PASSWD.to_owned() + "# a line of another kind\n"),
        ("shadow", "root::::::::\ncaio:left:::::::\n".to_owned()),
        ("group", "root::0:\nme::1000:\nboth::50:me,new\n".to_owned()),
        ("test", include_str!("session/accounts.sh").to_owned()),
    ];
    let files = files.each_ref().map(|(n, t)| (*n, t.as_str()));
    let (status, output) = talk(&files, &[("$ ", "sh /etc/test 2>&1; exit\n")]);
    assert_eq!(output, include_str!("session/accounts.out"));
    assert_eq!(status, 0);
}
