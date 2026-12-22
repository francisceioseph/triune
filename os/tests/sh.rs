//! Runs shell scripts on Triune OS and compares what they write with what
//! `dash` writes (ADR-0071): `os/tests/sh/NAME.sh`, and the output and the
//! status in `NAME.out`, made by `os/tests/sh/expect.sh`.

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use tos::mkfs::Fs;
use tvm::device::Disk;
use tvm::machine::{Config, Stop};
use tvm::platform::System;

/// No script here needs more instructions than this.
const LIMIT: u64 = 400_000_000;

/// RAM for the tests: 2 × 3¹⁴ trytes, 4374 pages. A script whose calls fill the
/// stack needs about 2200 (`deep`, below).
const RAM: usize = 9_565_938;

/// The programs that the scripts use.
const PROGRAMS: [&str; 17] = [
    "init", "sh", "echo", "cat", "chmod", "test", "true", "false", "sort", "grep", "ls", "env",
    "printf", "wc", "kill", "mkdir", "sleep",
];

/// Boots with `files` on the disk, types `input` at the shell, and returns how
/// the machine stopped and what it wrote after the kernel's two lines.
fn boot(files: &[(&str, &str)], input: &str) -> (Stop, String) {
    let mut fs = Fs::new(1000, 100);
    fs.add_device("/dev/console", 1).unwrap();
    fs.add_device("/dev/null", 4).unwrap();
    fs.mkdir("/tmp").unwrap();
    tos::add_libraries(&mut fs).unwrap();
    for name in PROGRAMS {
        let exec = tos::program(name).unwrap_or_else(|e| panic!("{name}: {}", e.join("\n")));
        fs.add_file(&format!("/bin/{name}"), &exec.to_octets())
            .unwrap();
    }
    fs.add_link("/bin/[", "/bin/test").unwrap();
    for (path, text) in files {
        fs.add_file(path, text.as_bytes()).unwrap();
    }
    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let config = Config { ram_size: RAM };
    let typed = input.as_bytes();
    let mut system =
        System::boot(config, &firmware, Some(&kernel), typed, Vec::new()).expect("boots");
    let disk = Cursor::new(fs.image().unwrap());
    system.attach_disk(Disk::new(Box::new(disk)).expect("a disk"));
    let stop = system.run(Some(LIMIT)).expect("no host I/O error");
    let output = String::from_utf8_lossy(&system.into_output()).into_owned();
    (stop, output.splitn(3, '\n').nth(2).unwrap_or("").to_owned())
}

/// Runs `os/tests/sh/NAME.sh` with the arguments of `expect.sh`, and compares.
fn check(name: &str) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/sh");
    let read = |ext: &str| fs::read_to_string(dir.join(format!("{name}.{ext}"))).unwrap();
    let run = "sh ./script one 'two words' '' four";
    let (stop, output) = boot(
        &[("/w/script", &read("sh"))],
        &format!("cd /w\n{run}\nexit\n"),
    );
    let Stop::Exit(status) = stop else {
        panic!("{name}: {stop:?}\n{output}");
    };
    let start = format!("/ $ cd /w\n/w $ {run}\n");
    let text = output.strip_prefix(&start).expect("the shell ran it");
    let text = text.strip_suffix("/w $ exit\n").expect("the shell went on");
    assert_eq!(format!("{text}status {status}\n"), read("out"), "{name}");
}

/// What the shell says of scripts with errors, which `dash` words in another
/// way: the script, the line and the problem. An error in how commands are
/// written ends the script, after the lines before it have run.
#[test]
fn errors_name_the_script_and_the_line() {
    let files = [
        ("/w/open", "echo a\n\nif true; then\n  echo b\n"),
        (
            "/w/wrong",
            "echo a\n# a comment\necho 'two\nlines'; fi\necho b\n",
        ),
        ("/w/quote", "echo a\necho \"b\n"),
        (
            "/w/run",
            "nosuch\ncd /nodir\n\\\n: < /nofile\nexport 2x\nshift 9\nbreak x\necho \"still $?\"\n",
        ),
        ("/w/name", "a-b() { :; }\n"),
        ("/w/sums", "echo $((2 + ))\necho never\n"),
        ("/w/zero", "i=0\necho a\necho $((7 / i))\n"),
        ("/w/inner", "echo a\necho \"$(if true; then\necho x)\"\n"),
        ("/w/here", "echo a\ncat <<END\nnever ends\n"),
        ("/w/deep", "f() { f; }\nf\n"),
        ("/w/octets", "echo a\n\0\n"),
    ];
    let input = "cd /w\nsh open\nsh wrong\nsh quote\nsh run\nsh name\nsh sums\nsh zero\nsh inner\nsh here\nsh deep\nsh octets\n\
                 sh none\nsh -z\necho $?\nexit\n";
    let (stop, output) = boot(&files, input);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "/ $ cd /w\n\
         /w $ sh open\na\n\
         open: 5: syntax error: unexpected end of the text\n\
         /w $ sh wrong\na\n\
         wrong: 4: syntax error: unexpected 'fi'\n\
         /w $ sh quote\na\n\
         quote: 3: syntax error: unexpected end of the text\n\
         /w $ sh run\n\
         run: 1: nosuch: command not found\n\
         run: 2: cd: /nodir: No such file or directory\n\
         run: 4: /nofile: No such file or directory\n\
         run: 5: export: 2x: not a name\n\
         run: 6: shift: there are only 0 arguments\n\
         run: 7: break: x: not a number\n\
         still 2\n\
         /w $ sh name\n\
         name: 1: syntax error: 'a-b' cannot name a function\n\
         /w $ sh sums\n\
         sums: 1: arithmetic: a number expected\n\
         /w $ sh zero\na\n\
         zero: 3: arithmetic: division by zero\n\
         /w $ sh inner\na\n\
         inner: 3: syntax error: 'fi' expected\n\
         /w $ sh here\na\n\
         here: 3: syntax error: unexpected end of the text\n\
         /w $ sh deep\n\
         deep: 1: f: too many calls inside each other\n\
         /w $ sh octets\n\
         sh: octets: not a script: it holds octets that are no text\n\
         /w $ sh none\n\
         sh: none: No such file or directory\n\
         /w $ sh -z\n\
         sh: -z: there is no such option\n\
         usage: sh [-aCefnux] [-o OPTION] [FILE [ARG...] | -c COMMANDS [NAME [ARG...]] | -s [ARG...]]\n\
         /w $ echo $?\n2\n\
         /w $ exit\n"
    );
}

/// Expansions at the prompt: what goes on over several lines, an error that
/// keeps only its own command from running, a here-document too long for a
/// pipe, and one read by `read`.
#[test]
fn expansions_work_at_the_prompt() {
    let line = "0123456789".repeat(7);
    let long = format!("{line}\n").repeat(40);
    let input = format!(
        "X=$(echo a\necho b)\necho $X $((1 +\n2))\necho $((1 / 0)) never\necho $?\n\
         cat <<END\nX is $X\nEND\ncat > /all <<'END'\n{long}END\ntest -s /all && echo \\\nkept\n\
         ls /tmp\nread a b\none two three\necho \"$b\"\n\
         set -u\necho $none\necho $?\nset +u\nPS1='[$?] '\nfalse\nPS2='$b '\necho 'x\ny'\n\
         trap 'echo caught' INT\nkill -INT $$\nPS1='$ '\nunset PS1\ncd /tmp\ncd -\nexit 4\n"
    );
    let (stop, output) = boot(&[], &input);
    assert_eq!(stop, Stop::Exit(4), "{output}");
    let typed = format!("> {line}\n").repeat(40);
    assert_eq!(
        output,
        format!(
            "/ $ X=$(echo a\n> echo b)\n/ $ echo $X $((1 +\n> 2))\na b 3\n\
             / $ echo $((1 / 0)) never\nsh: arithmetic: division by zero\n\
             / $ echo $?\n2\n\
             / $ cat <<END\n> X is $X\n> END\nX is a\nb\n\
             / $ cat > /all <<'END'\n{typed}> END\n\
             / $ test -s /all && echo \\\n> kept\nkept\n\
             / $ ls /tmp\n/ $ read a b\none two three\n/ $ echo \"$b\"\ntwo three\n\
             / $ set -u\n/ $ echo $none\nsh: none: not set\n/ $ echo $?\n2\n/ $ set +u\n\
             / $ PS1='[$?] '\n[0] false\n[1] PS2='$b '\n[0] echo 'x\ntwo three y'\nx\ny\n\
             [0] trap 'echo caught' INT\n[0] kill -INT $$\ncaught\n\
             [0] PS1='$ '\n$ unset PS1\n/ $ cd /tmp\n/tmp $ cd -\n/\n/ $ exit 4\n"
        )
    );
}

/// Letters that are not ASCII at the prompt (ADR-0096): the terminal takes one
/// away, and not one of its octets, and so does the shell in its line.
#[test]
fn letters_of_two_octets_at_the_prompt() {
    let input = "x=maçã日; echo ${#x} ${x%?} ${x#??}\necho ação日\x7f\x7f\x1b[Dõ!\n\
                 cat\nçã\x7f\x7fb日\x7f.\n\x04exit 4\n";
    let (stop, output) = boot(&[], input);
    assert_eq!(stop, Stop::Exit(4), "{output}");
    assert!(output.contains("\n5 maçã çã日\n"), "{output}");
    assert!(output.contains("\naçõ!ã\n"), "{output}");
    let typed = output.split_once("cat\n").expect("cat runs").1;
    assert_eq!(typed, "b.\nb.\n/ $ exit 4\n");
}

/// A script runs by its name, as a program does, also from another program;
/// and functions work at the prompt, over several lines.
#[test]
fn scripts_run_by_name_and_functions_at_the_prompt() {
    let files = [
        ("/bin/tool", "#!/bin/sh\necho \"$0: $# of $1\"\nexit 5\n"),
        ("/w/mine", "tool \"$@\"\necho \"mine $?\"\n"),
    ];
    let input = "tool a b\necho $?\ncd /w\n./mine\nchmod +x mine\n./mine 'x y'\nenv ./mine z\n./mine | cat\n\
                 hi() {\necho \"hi $1\"\n}\nhi Ada\n\
                 case $# in\n0) echo none\nesac\nreturn\n/w\necho $?\nexit 3\n";
    let (stop, output) = boot(&files, input);
    assert_eq!(stop, Stop::Exit(3), "{output}");
    assert_eq!(
        output,
        "/ $ tool a b\n/bin/tool: 2 of a\n\
         / $ echo $?\n5\n\
         / $ cd /w\n\
         /w $ ./mine\nsh: ./mine: Permission denied\n/w $ chmod +x mine\n\
         /w $ ./mine 'x y'\n/bin/tool: 1 of x y\nmine 5\n\
         /w $ env ./mine z\n/bin/tool: 1 of z\nmine 5\n\
         /w $ ./mine | cat\n/bin/tool: 0 of \nmine 5\n\
         /w $ hi() {\n> echo \"hi $1\"\n> }\n\
         /w $ hi Ada\nhi Ada\n\
         /w $ case $# in\n> 0) echo none\n> esac\nnone\n\
         /w $ return\n\
         /w $ /w\nsh: /w: Permission denied\n\
         /w $ echo $?\n126\n\
         /w $ exit 3\n"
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
            let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/sh");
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
    args arithmetic case descriptors dot fields functions getopts groups here loops mixed null options
    parameters patterns printf substitution traps words
}
