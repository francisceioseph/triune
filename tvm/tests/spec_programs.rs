//! The worked examples of the specification, run end to end on TVM.

use std::fmt::Write as _;

use tisa::instruction::{Imm15, Imm18, ImmOp, UpperOp};
use tisa::notation::Hept;
use tisa::ternary::split;
use tisa::{Instruction, Reg, Word};
use tvm::env::MinimalEnv;
use tvm::image::Image;
use tvm::machine::{Config, Machine, Stop};
use tvm::trap::Cause;

type TestMachine = Machine<MinimalEnv<&'static [u8], Vec<u8>, Vec<u8>>>;

fn boot(image: &str) -> TestMachine {
    let image = Image::parse(image).expect("valid image");
    let env = MinimalEnv::new(&b""[..], Vec::new(), Vec::new());
    Machine::boot(Config::default(), &image, env).expect("image fits")
}

/// An image whose code is `words`, followed by `data` trytes.
fn image(words: &[&str], data: &[i64]) -> String {
    let mut text = String::from("TRIUNE-IMAGE 1\nentry 0h1000\nsegment 0h1000\n");
    for w in words {
        writeln!(text, "w {w}").unwrap();
    }
    if !data.is_empty() {
        let data: Vec<String> = data.iter().map(ToString::to_string).collect();
        writeln!(text, "t {}", data.join(" ")).unwrap();
    }
    text
}

#[test]
fn hello_world_of_chapter_9() {
    let mut m = boot(include_str!("../examples/hello.tim"));
    assert_eq!(m.run(Some(100)).unwrap(), Stop::Exit(0));
    assert_eq!(m.steps(), 9);
    let (_, stdout, stderr) = m.into_env().into_inner();
    assert_eq!(String::from_utf8(stdout).unwrap(), "Hello, world!\n");
    assert_eq!(stderr, b"");
}

#[test]
fn reset_state_of_chapter_9() {
    let m = boot(&image(&["0h91"], &[]));
    assert_eq!(m.hart().pc(), Word::new(19_683).unwrap());
    // sp is the first address above the default RAM: 19 683 + 3¹⁵.
    assert_eq!(m.hart().regs.get(Reg::SP), Word::new(14_368_590).unwrap());
    assert_eq!(m.hart().regs.get(Reg::A0), Word::ZERO);
}

/// The routines of §5.12 and §6.13 end in `JALR zero, ra, 0`. A caller of
/// three instructions sets their arguments, calls them and exits with the
/// result in `a0`, which `exit` reduces modulo 256, so the tests also check
/// the full value in the register. Each `setup` entry may hold several words.
fn call(routine: &[&str], setup: &[&str], data: &[i64]) -> (Stop, Word) {
    // Caller layout: setup…, JAL ra, +k (to the routine), ADDI a5, zero, 1, ECALL, routine…
    let jal = Instruction::Jal {
        rd: Reg::RA,
        imm: Imm18::new(3).unwrap(),
    };
    let jal = Hept(jal.encode().into()).to_string();
    let mut words: Vec<&str> = setup.to_vec();
    words.push(&jal);
    words.extend(["0h10AZ1", "0h91"]);
    words.extend(routine);
    let mut m = boot(&image(&words, data));
    let stop = m.run(Some(100_000)).unwrap();
    (stop, m.hart().regs.get(Reg::A0))
}

/// `LUI` + `ADDI` words that load any constant into `rd` (spec §4.5).
fn li(rd: Reg, v: i64) -> String {
    let (hi, lo) = split(v.into(), 9);
    let lui = Instruction::Upper {
        op: UpperOp::Lui,
        rd,
        imm: Imm18::new(hi as i64).unwrap(),
    };
    let addi = Instruction::Imm {
        op: ImmOp::Addi,
        rd,
        rs1: rd,
        imm: Imm15::new(lo as i64).unwrap(),
    };
    format!(
        "{} {}",
        Hept(lui.encode().into()),
        Hept(addi.encode().into())
    )
}

/// `sum`: a0 ← 1 + 2 + … + n (spec §5.12).
const SUM: &[&str] = &[
    "0hBZ1",
    "0h31940543",
    "0h5BB11",
    "0hZ55Z1",
    "0hX041",
    "0hB5Z1",
    "0h1042",
];

#[test]
fn sum_of_chapter_5() {
    for n in [0_i64, 1, 10, 100, 2000, -5] {
        let (stop, a0) = call(SUM, &[&li(Reg::A0, n)], &[]);
        let expected = if n > 0 { n * (n + 1) / 2 } else { 0 };
        assert_eq!(a0, Word::new(expected.into()).unwrap(), "n = {n}");
        assert_eq!(stop, Stop::Exit((expected % 256) as u8));
    }
}

/// `fnv1a` (spec §6.13).
const FNV1A: &[&str] = &[
    "0h6NZZB51",
    "0h39YBBZ1",
    "0h15MD51",
    "0hBM8DDZ1",
    "0h32970643",
    "0h5C71",
    "0hCBB63",
    "0h15DBB66",
    "0h155Z1",
    "0hZ66Z1",
    "0hU041",
    "0hB5Z1",
    "0h1042",
];

/// FNV-1a computed on the host, for comparison.
fn fnv1a(bytes: &[u8]) -> u32 {
    bytes.iter().fold(2_166_136_261_u32, |h, &b| {
        (h ^ u32::from(b)).wrapping_mul(16_777_619)
    })
}

#[test]
fn fnv1a_of_chapter_6() {
    assert_eq!(fnv1a(b"a"), 3_826_002_220, "the value printed in §6.13");
    for text in ["a", "", "foobar", "Hello, world!"] {
        // Caller: 2 + 2 words of setup, then JAL, ADDI, ECALL; then the
        // routine; then the string.
        let caller = 4 + 3;
        let addr = 19_683 + 3 * (caller + FNV1A.len() as i64);
        let data: Vec<i64> = text.bytes().map(i64::from).collect();
        let setup = [li(Reg::A0, addr), li(Reg::A1, text.len() as i64)];
        let (stop, hash) = call(FNV1A, &[&setup[0], &setup[1]], &data);
        assert!(matches!(stop, Stop::Exit(_)), "{text:?}: {stop:?}");
        assert_eq!(
            hash,
            Word::new(fnv1a(text.as_bytes()).into()).unwrap(),
            "{text:?}"
        );
    }
}

#[test]
fn exceptions_stop_the_machine() {
    // Zeroed memory: the word after ECALL-less code is 0, an illegal instruction.
    let mut m = boot(&image(&["0h5Z1"], &[]));
    match m.run(Some(10)).unwrap() {
        Stop::Trap(trap) => {
            assert_eq!(trap.pc, Word::new(19_686).unwrap());
            assert!(matches!(trap.cause, Cause::IllegalInstruction(_)));
        }
        other => panic!("expected a trap, got {other:?}"),
    }
    // EBREAK stops the machine with a breakpoint.
    let mut m = boot(&image(&["0h92"], &[]));
    assert!(matches!(m.run(None).unwrap(), Stop::Trap(t) if t.cause == Cause::Breakpoint));
}

#[test]
fn step_limit() {
    // JAL zero, 0 loops forever.
    let mut m = boot(&image(&["0h41"], &[]));
    assert_eq!(m.run(Some(1000)).unwrap(), Stop::StepLimit);
    assert_eq!(m.steps(), 1000);
}
