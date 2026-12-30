//! Runs programs that use `libtobjc`, the runtime of Triune Objective-C (ADR-0031), on
//! Triune OS: C written by hand in the form `tobjc` emits.

mod screen;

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

/// Boots Triune OS with the C program `os/tests/objc/NAME.c` as the shell
/// that `init` starts; returns how the machine stopped and what the program
/// wrote.
fn run(name: &str) -> (Stop, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/objc")
        .join(format!("{name}.c"));
    let program = tos::objc_c_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    boot(&program)
}

/// Builds the Triune Objective-C program `os/tests/objc/NAME.to` and runs it
/// as `run` does.
fn run_to(name: &str) -> (Stop, String) {
    run_to_with(name, b"")
}

/// Runs `os/tests/objc/NAME.to` as `run_to` does, with `input` typed at
/// the console.
fn run_to_with(name: &str, input: &[u8]) -> (Stop, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/objc")
        .join(format!("{name}.to"));
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    boot_with(&program, input)
}

/// Runs `os/tests/objc/NAME.to` as `run_to` does, on a machine with `harts` harts.
fn run_to_on(name: &str, harts: usize) -> (Stop, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/objc")
        .join(format!("{name}.to"));
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    boot_on(&program, b"", LIMIT, harts)
}

/// Boots Triune OS with `program` as the shell that `init` starts.
fn boot(program: &tisa::exec::Executable) -> (Stop, String) {
    boot_with(program, b"")
}

/// Boots as `boot` does, with `input` typed at the console.
fn boot_with(program: &tisa::exec::Executable, input: &[u8]) -> (Stop, String) {
    boot_until(program, input, LIMIT)
}

/// Boots as `boot_with` does, for at most `limit` instructions.
fn boot_until(program: &tisa::exec::Executable, input: &[u8], limit: u64) -> (Stop, String) {
    boot_on(program, input, limit, 1)
}

/// Boots as `boot_until` does, on a machine with `harts` harts.
fn boot_on(
    program: &tisa::exec::Executable,
    input: &[u8],
    limit: u64,
    harts: usize,
) -> (Stop, String) {
    let init = tos::program("init").unwrap();
    let mut fs = Fs::new(2000, 100);
    fs.add_device("/dev/console", 1).unwrap();
    fs.add_file("/bin/init", &init.to_octets()).unwrap();
    fs.add_file("/bin/sh", &program.to_octets()).unwrap();
    if !program.uses.is_empty() {
        tos::add_libraries(&mut fs).unwrap();
    }
    let disk = Cursor::new(fs.image().unwrap());

    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let config = Config { ram_size: RAM };
    let mut system =
        System::boot(config, &firmware, Some(&kernel), input, Vec::new()).expect("boots");
    system.attach_disk(Disk::new(Box::new(disk)).expect("a disk"));
    system.set_harts(harts);
    let stop = system.run(Some(limit)).expect("no host I/O error");
    let output = String::from_utf8_lossy(&system.into_output()).into_owned();
    // The kernel's two lines of boot messages give sizes that depend on
    // the build.
    let rest = output.splitn(3, '\n').nth(2).unwrap_or("").to_owned();
    (stop, rest)
}

#[test]
fn the_runtime_sends_messages() {
    let (stop, output) = run("runtime");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "offsets: 9 57 60\n\
         nil: 0 0 1\n\
         count: 2\n\
         (Animal says ...)\n\
         Woof\n\
         ...\n\
         inherited: Rex has 4 legs\n\
         64-bit: 5000000000\n\
         stack: 7654321\n\
         responds: 1 0 1\n\
         description: Dog, 3 octets\n\
         after retain and release: 2\n\
         Rex leaves\n\
         Tom leaves\n\
         count: 0\n\
         Woof\n"
    );
}

#[test]
fn a_message_nobody_answers_aborts() {
    let (stop, output) = run("missing");
    assert_eq!(output, "before\nTOObject does not respond to fly\n");
    assert_eq!(stop, Stop::Exit(134), "128 + SIGABRT, passed on by init");
}

/// The M5 demos so far, in Triune Objective-C, run from the shell: `zoo`,
/// and `shapes`, which imports the library module `Shapes`.
#[test]
fn the_demos_run_from_the_shell() {
    let image = tos::system_disk().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let firmware = tos::firmware().unwrap();
    let kernel = tos::kernel().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let config = Config { ram_size: RAM };
    let mut system = System::boot(
        config,
        &firmware,
        Some(&kernel),
        &b"zoo\nzoo | wc -l\nshapes\n"[..],
        Vec::new(),
    )
    .expect("boots");
    system.attach_disk(Disk::new(Box::new(Cursor::new(image))).expect("a disk"));
    let stop = system.run(Some(LIMIT)).expect("no host I/O error");
    let output = String::from_utf8_lossy(&system.into_output()).into_owned();
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let session = output.split_once("/home/me $ ").map_or("", |(_, s)| s);
    assert_eq!(
        session,
        "zoo\n\
         3 animals\n\
         Rex, 4 legs: Woof\n\
         Kiwi, 2 legs: (an animal would say ...) Tweet\n\
         Snail, 0 legs: ...\n\
         Rex knows 3 tricks\n\
         Rex may want food\n\
         Gary, 0 legs: ...\n\
         Rex has more legs than Kiwi\n\
         Gary has fewer legs than Kiwi\n\
         the zoo: Rex, Kiwi, Gary\n\
         the zoo walks on 6 legs\n\
         Kiwi has 2 legs\n\
         3 more to come: [lion, tiger, bear]\n\
         nobody has 0 legs\n\
         Ant, 6 legs: ...\n\
         Ant leaves the zoo\n\
         after the visit, 3 animals\n\
         Sam looks after Rex\n\
         Sam goes home\n\
         Rex has no keeper now\n\
         Gary leaves the zoo\n\
         Kiwi leaves the zoo\n\
         Rex leaves the zoo\n\
         0 animals, 0 objects alive\n\
         /home/me $ zoo | wc -l\n     24\n\
         /home/me $ shapes\n\
         dot #1: area 1 units\n\
         square #2: area 9 units\n\
         doubled: 2 18\n\
         2 shapes\n\
         hello!\n\
         I am square\n\
         I am a label\n\
         tag\n\
         square #2: area 9 units\n\
         none has area 0\n\
         dot #1: area 1 units\n\
         /home/me $ \n"
    );
}

/// `defer` runs on every way out of a scope, last first, between the
/// releases of the scope's objects; errors propagate through the scopes
/// they leave to the `catch` that takes their class (ADR-0037).
#[test]
fn defer_and_errors_leave_scopes_in_order() {
    let (stop, output) = run_to("errors");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "defer 2\n\
         free b\n\
         defer 1\n\
         free a\n\
         early(1) = 1\n\
         defer 2\n\
         free b\n\
         end of early\n\
         defer 1\n\
         free a\n\
         early(0) = 0\n\
         body 0\n\
         step 0\n\
         step 1\n\
         step 2\n\
         loaded 4\n\
         leave load\n\
         free load\n\
         got 4\n\
         leave load\n\
         free load\n\
         missing nope\n\
         errors: nope: not found\n\
         leave load\n\
         free load\n\
         other: empty name\n\
         outer caught it\n\
         inner got 4\n\
         defer caught empty name\n\
         free mine\n\
         free lost\n\
         inner got 2\n\
         inner caught nope: not found\n\
         busy threw nope: not found\n\
         free arg\n\
         refused\n\
         free none\n\
         try? gave nil\n\
         try? gave a note\n\
         free back\n\
         0 objects alive\n"
    );
}

/// A string literal describes the values it holds (ADR-0038).
#[test]
fn strings_describe_their_values() {
    let (stop, output) = run_to("interpolation");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "n = -42, true, unknown, C, Rex\n\
         a point: (3, -4); nothing: nil\n\
         nested: [2] and [1, 2]\n\
         reals: 0.1 0.3333333333333333 0.43333333333333335 0.5 0.1\n\
         quotes \"Rex\" and \\(not this)\n\
         0 objects alive\n"
    );
}

/// The ternary reals of Tri-C are types of `TObjC` like the others (ADR-0104).
#[test]
fn ternary_reals() {
    let (stop, output) = run_to("reals");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "2.25 kg, 0.5, 1.124999999964150350115\n\
         3.25 58\n\
         1058\n\
         nil: 0 0 after 9.75\n\
         integral: 6\n\
         root: 1.802775637731994646559\n\
         error: below zero\n\
         0.3333333333333333333333 0.6666666666666666666667 0.03703703703703703703704 0.1 \
         0.10000000000318663554532 inf nan\n\
         1 -1 0 1 1 -1\n\
         more\n\
         0 objects alive\n"
    );
}

/// Closures capture by value, strongly or weakly, and free what they hold
/// (ADR-0052).
#[test]
fn closures_capture_and_let_go() {
    let (stop, output) = run_to("closures");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "15 21\n\
         Rex 1000 word\n\
         421\n\
         Rex 1\n\
         no label\n\
         label of Rex\n\
         7\n\
         107 0\n\
         the counter is gone\n\
         [d, al, bob, eve, carol]\n\
         [a, b, c, d]\n\
         [d, c, b, a]\n\
         few calls\n\
         0 objects alive\n"
    );
}

/// Tasks end with their scopes, actors have one method running at a time, and counts
/// and weak references hold when threads share objects (ADR-0115), with one hart
/// and with three.
#[test]
fn tasks_and_actors() {
    for harts in [1, 3] {
        let (stop, output) = run_to_on("tasks", harts);
        assert_eq!(stop, Stop::Exit(0), "{output}");
        assert_eq!(
            output,
            "125 59 low and high 0.5 -1\n\
             126 again\n\
             number 3\n\
             a negative number\n\
             nothing\n\
             70 130\n\
             Ana has only 70\n\
             account of Rui\n\
             Ana\n\
             7 1070\n\
             [part 0: 25, part 1: 21, part 2: 16, part 3: 16, part 4: 17]\n\
             [1200, 1200, 1200]\n\
             0 objects alive\n",
            "{harts} harts"
        );
    }
}

/// Keys that leave a dictionary, among others that hash alike (tobjc/language.md §8).
#[test]
fn dictionaries_give_up_their_keys() {
    let (stop, output) = run_to("dictionary");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "22 keys, 22 of them listed, 0 wrong\n\
         4 5 33\n\
         0\n\
         0 objects alive\n"
    );
}

/// References counted in `dealloc`, weak ones, and a cache of methods that
/// grows (ADR-0053).
#[test]
fn references_are_counted_to_the_end() {
    let (stop, output) = run_to("counts");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "2 1\n\
         1 goes, 2 held, weak nil\n\
         nil nil\n\
         2 goes, 2 held, weak nil\n\
         408\n\
         1 objects alive\n"
    );
}

/// Views in a tree, windows, the chain of responders, and springs and
/// struts (ADR-0054).
#[test]
fn views_nest_and_pass_keys_on() {
    let (stop, output) = run_to("views");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    // The box is drawn over the main window, with its title, and the
    // label in its corner is cut at the corner's edge.
    let dots = ".".repeat(69);
    assert_eq!(
        screen.left,
        [format!(
            "Names\n\
             a{dots}\n\
             {:70}b.........\n\
             \n\
             \n\
             {:10}+------ Box -------+\n\
             {:10}|c.................|\n\
             {:10}|                  |\n\
             {:10}|   cl             |\n\
             {:10}|                  |\n\
             {:10}+------------------+",
            "", "", "", "", "", "", ""
        )]
    );
    // With b gone, the main window holds the label, a and middle. The
    // narrower window takes 20 columns from a's width, from b's left
    // margin, and 10 from each margin of middle.
    assert_eq!(
        screen.text(),
        "app got x\n\
         c got y\n\
         a got z\n\
         app got w\n\
         a is in the main window's content: true\n\
         a 1,0 1x50, b 2,50 1x10, middle 3,20 1x20\n\
         main holds 3 views"
    );
}

/// The instructions of the module TISA (ADR-0122), against `tisa` and TVM: which
/// words are one, how each is written and read back, and what it does.
#[test]
fn instructions_agree_with_the_architecture() {
    use tisa::{Instruction, Reg, Word};
    use tvm::bus::{Bus, Ram};
    use tvm::hart::Hart;

    /// The numbers of `instructions.to`, from the same seeds.
    struct Numbers(i64);
    impl Numbers {
        fn next(&mut self) -> i64 {
            self.0 = (self.0 * 1597 + 51_749) % 244_944;
            self.0 / 8
        }

        fn number(&mut self) -> Word {
            let v = match self.next() % 4 {
                0 => self.next() % 81 - 40,
                1 => 19_683 + self.next() % 90 - 4,
                kind => {
                    let v = self.next() * 124_000_000 + self.next() * 4000 + self.next();
                    if kind == 2 { v } else { -v }
                }
            };
            Word::wrapping(v.into())
        }
    }

    let word = |v: i64| Word::new(v.into()).expect("a word");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/instructions.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = boot_until(&program, b"", 4 * LIMIT);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let (wrong, lines): (Vec<&str>, Vec<&str>) = output.lines().partition(|l| l.starts_with('?'));
    assert_eq!(lines.len(), 3000);
    let (mut ran, mut illegal) = (0, 0);
    for (trial, line) in (0_i64..).zip(lines) {
        let field: Vec<&str> = line.split('|').collect();
        let w = word(field[0].parse().expect("a number"));
        let instruction = Instruction::decode(w);
        let text = instruction.map_or(String::new(), |i| i.to_string());
        assert_eq!(field[1], text, "{line}");
        assert_eq!(
            field[2],
            if text.is_empty() { "-" } else { "same" },
            "{line}"
        );

        let mut numbers = Numbers(trial);
        let mut ram = Ram::new(word(19_683), 81);
        let mut hart = Hart::new(word(19_683));
        for r in Reg::all() {
            hart.regs.set(r, numbers.number());
        }
        let mut words: Vec<Word> = (1..27).map(|_| numbers.number()).collect();
        words[0] = word(1 + 200 * 19_683);
        words.insert(0, w);
        let trytes = words.iter().flat_map(|w| w.to_trytes());
        for (at, t) in (19_683..).zip(trytes) {
            ram.write(word(at), t).expect("memory");
        }
        let left_out = instruction.is_ok_and(|i| {
            let op = i.opcode();
            op.is_privileged() || op.is_extension_f() || op.mnemonic().contains(".W")
        });
        if left_out {
            assert!(field[3].starts_with("this machine does not run "), "{line}");
        } else {
            let cause = hart
                .step(&mut ram)
                .map_or_else(|t| t.cause.name(), |()| "ran");
            assert_eq!(field[3], cause, "{line}");
            ran += i32::from(cause == "ran");
            illegal += i32::from(cause == "illegal-instruction");
        }
        assert_eq!(field[4], hart.pc().to_string(), "{line}");
        let trytes = ram.as_slice();
        let memory = trytes
            .chunks(3)
            .map(|t| Word::from_trytes([t[0], t[1], t[2]]));
        let sum = Reg::all()
            .map(|r| hart.regs.get(r))
            .chain(memory)
            .fold(0_i128, |sum, v| {
                (sum * 31 + i128::from(v) % 1_000_003) % 1_000_003
            });
        assert_eq!(field[5], sum.to_string(), "{line}");
    }
    assert!(ran > 1000 && illegal > 150, "{ran} ran, {illegal} illegal");
    assert_eq!(
        wrong,
        [
            "? add a0, a1, a2: 3841858",
            "? FOO a0: no instruction is called FOO",
            "? ADD a0, a1: ADD has the operands rd, rs1, rs2",
            "? ADDI a0, a1, 7174454: imm15 holds -7174453 to 7174453",
            "? ADDI a0, q1, 1: q1 is no register for rs1",
            "? LW a0, a1: imm15(rs1) is wanted, not a1",
            "? WRAPU a0, a1, 33: a width is 1 to 32 bits, not 33",
            "? LR.W a0, 3(a1): this address has no offset",
            "? CSRRS a0, foo, zero: foo is no CSR",
            "? ECALL a0: ECALL has no operands",
            "? JAL ra, +0t10: 59887",
            "? B3 n1,p1, 1,2,-122: offP holds -121 to 121",
        ]
    );
}

/// The gates of the Logic Lab are the instructions, and its circuits come from a text
/// and go back to it (ADR-0122).
#[test]
fn circuits_have_the_values_of_their_gates() {
    let (stop, output) = run_to("circuits");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output, include_str!("objc/circuits.expected"));
}

/// What the Trit Inspector does with a number (ADR-0066), against the
/// reference model, which works trit by trit.
#[test]
fn numbers_agree_with_the_reference_model() {
    use tisa::Word;
    use tref::trits::Trits;
    let (stop, output) = run_to("numbers");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut seen = Vec::new();
    let (limits, numbers): (Vec<&str>, Vec<&str>) =
        output.lines().partition(|l| l.starts_with('?'));
    let largest = (3_i128.pow(27) - 1) / 2;
    let fits = |text: &str, v: i128| {
        if v.abs() <= largest {
            format!("? {text} {v} ")
        } else {
            format!("? {text} 0 overflow")
        }
    };
    assert_eq!(
        limits,
        [
            fits("3812798742493", 3_812_798_742_493),
            fits("3812798742494", 3_812_798_742_494),
            fits("9999999999999", 9_999_999_999_999),
            fits("-3812798742493", -3_812_798_742_493),
            fits("0hDDDDDDDDD", largest),
            fits(
                "0h1MMMMMMMMM",
                27_i128.pow(9) - 12 * (27_i128.pow(9) - 1) / 26
            ),
            fits("0hLLLLLLLLL", -largest),
            fits("0h1000000000", 27_i128.pow(9)),
            fits("3812798742492+1", largest),
            fits("3812798742493+1", largest + 1),
            fits("-3812798742493-1", -largest - 1),
            fits("0-3812798742493", -largest),
            fits("1270932914164*3", 1_270_932_914_164 * 3),
            fits("1270932914165*3", 1_270_932_914_165 * 3),
        ]
    );
    for line in numbers {
        let field: Vec<&str> = line.split(' ').collect();
        let v: i128 = field[0].parse().expect("a number");
        let trits = Trits::from_word(Word::new(v).expect("a word"));
        let low = trits.low(9);
        // To the right, each trit takes the place of the one below.
        let right = |t: &Trits| t.high(1);
        let want = [
            trits.neg(),
            trits.shl(1).low(27),
            right(&trits),
            low.clone(),
            low.shl(1).low(9),
        ];
        for (text, want) in field[1..6].iter().zip(&want) {
            assert_eq!(text.parse::<i128>().unwrap(), want.to_i128(), "{line}");
        }
        let written: String = (0..trits.width().max(1))
            .rev()
            .map(|i| ['T', '0', '1'][usize::try_from(trits.trit(i) as i8 + 1).unwrap()])
            .collect();
        assert_eq!(field[7], written, "{line}");
        let digits: String = (0..trits.width().max(1).div_ceil(3))
            .rev()
            .map(|i| {
                let d = trits.high(3 * i).low(3).to_i128();
                let of = |s: &str, d: i128| char::from(s.as_bytes()[usize::try_from(d).unwrap()]);
                if d < 0 {
                    of("0ZYXWVUSRQPNML", -d)
                } else {
                    of("0123456789ABCD", d)
                }
            })
            .collect();
        assert_eq!(field[6], digits, "{line}");
        // Typed again, both give the number.
        assert_eq!((field[8], field[9]), (field[0], field[0]), "{line}");
        seen.push(v);
    }
    assert_eq!(seen.len(), 69);
    assert!(seen.contains(&largest) && seen.contains(&-largest));
}

/// What changes files, undone and done again (ADR-0068): the program compares
/// the tree of files after each, and prints what differs.
#[test]
fn changes_of_files_come_undone() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/bin.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = boot_until(&program, b"", 10 * LIMIT);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "20 changes, 40 refused\n\
         no: none is not there any more\n\
         no: home holds what is yours, and stays where it is\n\
         no: .bin is the Bin, and stays where it is\n\
         no: a cannot go into itself\n\
         no: /t/none is not there any more\n\
         a is in the Bin\n\
         x is in the Bin\n\
         the other x is too\n\
         no: There is a x there already\n\
         long 0\n\
         long 1\n\
         long 2\n\
         a long copy\n\
         y over x\n\
         1 octets\n\
         no: x copy is not in the Bin any more\n\
         0 in the Bin\n\
         copied: /t/a\n"
    );
}

/// Pictures in PPM files (ADR-0076): what Paint writes, read back; a file in
/// P3 made elsewhere, each value to the nearest channel; and files that it
/// refuses, each with why.
#[test]
fn pictures_are_kept_in_ppm() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/ppm.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = boot_until(&program, b"", 10 * LIMIT);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let channels = [
        -13, 0, 13, 13, 13, 13, 0, 0, 0, 5, -7, 2, -1, 1, -13, 13, -13, 0,
    ];
    let octets = channels
        .iter()
        .map(|c| (c + 13).to_string())
        .collect::<Vec<_>>()
        .join(" ");
    let pixels = |c: &[i64]| {
        c.chunks(3)
            .map(|p| format!(" {} {} {}", p[0], p[1], p[2]))
            .collect::<Vec<_>>()
            .join(",")
    };
    // A value v of 0 … most is the channel nearest to 26 v / most, less 13.
    // The quotient, and one more when the remainder is half the divisor or more.
    let nearest = |v: i64, most: i64| {
        let (q, r) = ((26 * v) / most, (26 * v) % most);
        q + i64::from(2 * r >= most) - 13
    };
    let elsewhere: Vec<i64> = [0, 128, 255, 64, 191, 200]
        .iter()
        .map(|&v| nearest(v, 255))
        .collect();
    let expected = format!(
        "P6|3 2|26| {octets}\n\
         3 × 2:{}\n\
         names\n\
         2 × 1:{}\n\
         1 × 1:{}\n\
         no: d.ppm is not a picture in PPM\n\
         no: e.ppm is 2000 × 10: Paint opens pictures up to 1024 × 768\n\
         no: f.ppm ends before its picture does\n\
         no: g.ppm is not a picture in PPM\n\
         no: /none.ppm: No such file or directory\n",
        pixels(&channels),
        pixels(&elsewhere),
        pixels(&[-13, 13, 13]),
    );
    assert_eq!(output, expected);
}

/// A text (ADR-0070), against a plain string that gets the same changes: the
/// program prints what differs.
#[test]
fn changes_of_text_come_undone() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/text.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = boot_until(&program, b"", 10 * LIMIT);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "24 octets in 4 lines\n\
         a program is not text\n\
         1 2: 1 2 -1 -1\n\
         -1\n"
    );
}

/// Documents (ADR-0107): what saving keeps of a file, and drafts of texts and of
/// pictures.
#[test]
fn documents_lose_nothing() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/documents.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = boot_until(&program, b"", 10 * LIMIT);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output, include_str!("objc/documents.out"));
}

/// Pages of HTML and their addresses, with 3000 texts that are wrong in some way
/// (milestone M30).
#[test]
fn pages_from_anywhere() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/pages.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = boot_until(&program, b"", 10 * LIMIT);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(output, include_str!("objc/pages.out"));
}

/// Windows as texts (ADR-0111): what is read is written again, each mistake has its
/// line, and the module in `TObjC` compiles.
#[test]
fn interfaces_are_texts() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objc/interface.to");
    let program = tos::objc_program(&path).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let (stop, output) = boot_until(&program, b"", 10 * LIMIT);
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let (output, module) = output.split_once("----\n").expect("a module");
    assert_eq!(output, include_str!("objc/interface.out"));
    let folder = std::env::temp_dir().join(format!("triune-interface-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("Sample.to");
    std::fs::write(&file, module).unwrap();
    let made = tos::objc_program(&file);
    std::fs::remove_dir_all(&folder).unwrap();
    made.unwrap_or_else(|e| panic!("{}\n{module}", e.join("\n")));
}

/// A window described by what it shows (ADR-0066), without a frame, in a
/// terminal: the same body as on the screen, in cells.
#[test]
fn a_scene_in_the_terminal() {
    let input = "\r\r\tÁdç日\x7f\x7fã\r!\t+\x1b[D \t \t\x1b[C\tth\r\x1bq";
    let (stop, output) = run_to_with("scene", input.as_bytes());
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    let lines: Vec<&str> = screen.left[0].lines().map(str::trim_end).collect();
    // The room that is left is the list's, and 0t1TT = 5.
    let right = |text: &str| format!("{text:>76}");
    assert_eq!(lines[1], "  Hello, Ádã!");
    assert_eq!(lines[3], right("2"));
    assert_eq!(lines[5], format!("  [ Less ]{:>68}", "[ More ]"));
    assert_eq!(
        lines[7..14],
        [
            "   Name  Ádã!",
            "  Trits  000 +0+",
            "",
            "  [x] Loud   Ten    Three    More",
            "",
            "  one",
            "  two"
        ]
    );
    assert_eq!(lines[21..], ["  10     LOUD   base 1", "  last"]);
    assert!(
        screen.text().contains("opened three for Ádã!"),
        "{}",
        screen.text()
    );
}

/// Controls act through closures, by keys and by clicks, and an alert
/// keeps the keys and clicks until a button is chosen (ADR-0054).
#[test]
fn controls_act_on_keys_and_clicks() {
    // Rows and columns of a click are counted from 1.
    let click =
        |row: usize, column: usize| format!("\x1b[<0;{column};{row}M\x1b[<0;{column};{row}m");
    let input = [
        "\tAda\r".to_owned(),
        "\t ".to_owned(),
        "\t\x1b[B\r".to_owned(),
        click(8, 3),
        click(8, 3),
        "\x1b[<65;3;6M\r".to_owned(),
        click(11, 2),
        "\x1b[C\r".to_owned(),
        click(11, 2),
        click(11, 12),
        click(13, 34),
        click(11, 12),
    ]
    .concat();
    let (stop, output) = run_to_with("controls", input.as_bytes());
    assert_eq!(stop, Stop::Exit(0), "{output}");
    let mut screen = screen::Screen::new(24, 80);
    screen.play(&output);
    // The wheel scrolled the list by a line.
    assert_eq!(
        screen.left,
        ["Name: Ada\n\
          \n\
          [x] Loud\n\
          \n\
          two\n\
          three\n\
          four\n\
          five\n\
          \n\
          \n\
          [ OK ]    [ Quit ]"]
    );
    // Tab reaches the field, the box and the list in turn. A second click
    // soon after the first at the same place opens. The alert is in the
    // middle of the screen; Right and Enter choose No, and a click on Quit
    // while it shows does nothing.
    assert_eq!(
        screen.text(),
        "name Ada\n\
         loud true\n\
         selected two\n\
         open two from 0\n\
         selected four\n\
         open four from 0\n\
         open four from 1\n\
         alert chose 1 at 9,30\n\
         alert chose 0 at 9,30\n\
         quit\n\
         1 objects alive"
    );
}

/// The system layer forks, waits, pipes and redirects (ADR-0039).
#[test]
fn processes_fork_pipe_and_wait() {
    let (stop, output) = run_to("processes");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "before fork\n\
         parent read: through the pipe\n\
         writer: exit 3, signal 0\n\
         killed: exit 0, signal 9\n\
         child: nosuch: No such file or directory\n\
         exec: exit 127, signal 0\n\
         no children left\n\
         now in /bin\n"
    );
}

/// Programs are linked with collection (ADR-0040): one that uses nothing
/// of the C library or of `libtobjc` carries none of it, whether written
/// in C or in Triune Objective-C.
#[test]
fn programs_carry_only_what_they_reach() {
    let size = |e: tisa::exec::Executable| e.to_octets().len();
    let empty = std::env::temp_dir().join(format!("tos-empty-{}.to", std::process::id()));
    std::fs::write(
        &empty,
        "module Empty;\n\nfunc main(argc: int, argv: char **) -> int {\n    return 0;\n}\n",
    )
    .unwrap();
    let to = size(tos::objc_program(&empty).unwrap_or_else(|e| panic!("{}", e.join("\n"))));
    let _ = std::fs::remove_file(&empty);
    let c = size(tos::program("true").unwrap());
    // Before collection, `true` was 25 752 octets and the empty TObjC
    // program 70 366. Some 600 of these are the lock that `exit` takes (ADR-0114), and 400 the walk
    // through the open streams, which `exit` flushes as C11 §7.22.4.4 asks.
    // Streams in memory (ADR-0126), which it flushes too, are 700 more in `true`.
    assert!(c < 5_000, "true is {c} octets");
    assert!(to < 4_000, "an empty TObjC program is {to} octets");
}

/// Methods that the program never names are left out (ADR-0040): the rest
/// run as before, a selector named only as a value still finds its method,
/// and every object is released.
#[test]
fn methods_no_selector_reaches_are_left_out() {
    let (stop, output) = run_to("pruned");
    assert_eq!(stop, Stop::Exit(0), "{output}");
    assert_eq!(
        output,
        "count 2\nresponds to checked: true\n0 objects alive\n"
    );
}
