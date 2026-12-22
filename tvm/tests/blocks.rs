//! Blocks change only how fast TVM runs (ADR-0056): `run`, which uses
//! them, and `step`, which does not, must leave the same machine after the
//! same number of instructions.
//!
//! Each trial is a random program in firmware, with timer interrupts, traps,
//! devices, translation, and stores into its own code. It stops both
//! machines at random points and compares every register, CSR and device,
//! and all of RAM. The generator is seeded: a failure names a trial, and
//! `BLOCK_TRIALS` asks for more of them.

use std::fmt::Write as _;
use std::io::Cursor;

use tisa::instruction::{
    CsrOp, DivMode, DivOp, Imm, ImmOp, LoadOp, RealOp, RegOp, StoreOp, UpperOp, Width,
};
use tisa::notation::Hept;
use tisa::privileged::Csr;
use tisa::real::Format;
use tisa::ternary::split;
use tisa::{FReg, Instruction, Reg, Word};
use tvm::bus::Bus;
use tvm::device::{BLOCK_OCTETS, Disk};
use tvm::image::Image;
use tvm::machine::{Config, Stop};
use tvm::platform::{MIN_RAM_SIZE, System};

/// How many programs to run, unless `BLOCK_TRIALS` says otherwise.
const TRIALS: u64 = 400;
/// The first address of the firmware.
const BASE: i64 = 19_683;
/// The instructions of the random part of a program: several granules.
const BODY: usize = 300;
/// How long each program runs.
const STEPS: u64 = 6_000;

type TestSystem = System<Cursor<Vec<u8>>, Vec<u8>>;

/// `SplitMix64`, as in the tests of `tref`.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn within(&mut self, max: i64) -> i64 {
        self.below(2 * max as u64 + 1) as i64 - max
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as u64) as usize]
    }
}

fn imm<const T: u32>(v: i64) -> Imm<T> {
    Imm::new(v).expect("in range")
}

fn addi(rd: Reg, rs1: Reg, v: i64) -> Instruction {
    Instruction::Imm {
        op: ImmOp::Addi,
        rd,
        rs1,
        imm: imm(v),
    }
}

/// `LUI` and `ADDI`, which load any constant (spec §4.5).
fn li(rd: Reg, v: i64) -> [Instruction; 2] {
    let (high, low) = split(v.into(), 9);
    let lui = Instruction::Upper {
        op: UpperOp::Lui,
        rd,
        imm: imm(high as i64),
    };
    [lui, addi(rd, rd, low as i64)]
}

fn csr(op: CsrOp, rd: Reg, csr: Csr, rs1: Reg) -> Instruction {
    Instruction::Csr { op, rd, csr, rs1 }
}

/// The registers of the random part. The handler has `SP` to itself.
fn reg(rng: &mut Rng) -> Reg {
    loop {
        let r = Reg::new(rng.within(13) as i8).expect("a field");
        if r != Reg::SP {
            return r;
        }
    }
}

/// Registers that start with an address, and are rarely overwritten.
const POINTERS: [Reg; 6] = [Reg::GP, Reg::TP, Reg::A1, Reg::A2, Reg::A3, Reg::A4];

/// One random instruction of the body.
#[allow(clippy::too_many_lines)] // one arm for each form of instruction
fn instruction(rng: &mut Rng) -> Instruction {
    let rd = match reg(rng) {
        r if POINTERS.contains(&r) && rng.below(8) > 0 => Reg::T0,
        r => r,
    };
    let (rs1, rs2) = (reg(rng), reg(rng));
    let pointer = rng.pick(&POINTERS);
    let near = imm(if rng.below(3) > 0 {
        3 * rng.within(20)
    } else {
        rng.within(60)
    });
    let width = Width::from_code(rng.pick(&[8, -8, 16, -16, 32, -32, 1, -1, 13])).expect("valid");
    match rng.below(37) {
        32.. => real(rng, rd, rs1, pointer, near),
        0..=4 => Instruction::Reg {
            op: rng.pick(RegOp::ALL),
            rd,
            rs1,
            rs2,
        },
        5..=9 => Instruction::Imm {
            op: rng.pick(ImmOp::ALL),
            rd,
            rs1,
            imm: imm(rng.within(40)),
        },
        10 => Instruction::Div {
            op: rng.pick(DivOp::ALL),
            mode: rng.pick(&[DivMode::Truncate, DivMode::Nearest, DivMode::Floor]),
            rd,
            rs1,
            rs2,
        },
        11 => Instruction::Wrap { width, rd, rs1 },
        12 => Instruction::Bmul {
            width,
            rd,
            rs1,
            rs2,
        },
        13 => Instruction::Bmulh {
            width: Width::unsigned(width.bits()).expect("valid"),
            rd,
            rs1,
            rs2,
        },
        14..=17 => Instruction::Load {
            op: rng.pick(LoadOp::ALL),
            rd,
            rs1: pointer,
            imm: near,
        },
        18..=21 => Instruction::Store {
            op: rng.pick(StoreOp::ALL),
            rs2,
            rs1: pointer,
            imm: near,
        },
        22 => Instruction::Upper {
            op: rng.pick(UpperOp::ALL),
            rd,
            imm: imm(rng.within(5)),
        },
        23 => Instruction::Jal {
            rd,
            imm: imm(rng.within(40)),
        },
        24..=26 => {
            let mut off = || imm(rng.within(12));
            let (off_n, off_z, off_p) = (off(), off(), off());
            Instruction::B3 {
                rs1,
                rs2,
                off_n,
                off_z,
                off_p,
            }
        }
        27 => Instruction::Jalr {
            rd,
            rs1: pointer,
            imm: near,
        },
        28 => csr(
            CsrOp::Csrrs,
            rd,
            rng.pick(&[Csr::Cycle, Csr::Instret, Csr::Sstatus, Csr::Sip]),
            Reg::ZERO,
        ),
        29 => rng.pick(&[
            Instruction::LrW { rd, rs1: pointer },
            Instruction::ScW {
                rd,
                rs1: pointer,
                rs2,
            },
        ]),
        30 => rng.pick(&[
            Instruction::Ecall,
            Instruction::Wfi,
            Instruction::SfenceVma { rs1: Reg::ZERO },
        ]),
        // A load from the pointer to code and a store back to code: a copy
        // of an instruction over another.
        _ => Instruction::Store {
            op: StoreOp::Sw,
            rs2: Reg::S0,
            rs1: Reg::GP,
            imm: imm(3 * rng.within(40)),
        },
    }
}

/// One of extension "F", with few registers, so that what one leaves the next has.
fn real(rng: &mut Rng, rd: Reg, rs1: Reg, pointer: Reg, near: Imm<15>) -> Instruction {
    let mut freg = || FReg::new(rng.within(3) as i8).expect("a field");
    let (fd, fs1, fs2, fs3) = (freg(), freg(), freg(), freg());
    let format = rng.pick(&[Format::F27, Format::F54]);
    match rng.below(8) {
        0 | 1 => Instruction::Real {
            op: rng.pick(RealOp::ALL),
            format,
            fd,
            fs1,
            fs2,
        },
        2 => Instruction::Fma {
            format,
            fd,
            fs1,
            fs2,
            fs3,
        },
        3 => Instruction::Fcmp { rd, fs1, fs2 },
        4 => Instruction::Ftow {
            mode: DivMode::Nearest,
            rd,
            fs1,
        },
        5 => Instruction::Wtof { format, fd, rs1 },
        6 => Instruction::LoadReal {
            format,
            fd,
            rs1: pointer,
            imm: near,
        },
        _ => Instruction::StoreReal {
            format,
            fs2,
            rs1: pointer,
            imm: near,
        },
    }
}

/// Three instructions that copy one instruction near them over another, so
/// that loops change while they run.
fn copy_near(rng: &mut Rng) -> [Instruction; 3] {
    let here = Instruction::Upper {
        op: UpperOp::Auipc,
        rd: Reg::T1,
        imm: imm(0),
    };
    let load = Instruction::Load {
        op: LoadOp::Lw,
        rd: Reg::T2,
        rs1: Reg::T1,
        imm: imm(3 * rng.within(30)),
    };
    let store = Instruction::Store {
        op: StoreOp::Sw,
        rs2: Reg::T2,
        rs1: Reg::T1,
        imm: imm(3 * rng.within(15)),
    };
    [here, load, store]
}

/// The trap handler: it skips an instruction that trapped, and after an
/// interrupt of the timer asks for the next one `period` ticks later.
fn handler(period: i64) -> Vec<Instruction> {
    let timer = li(Reg::A5, -4374);
    vec![
        csr(CsrOp::Csrrw, Reg::ZERO, Csr::Mscratch, Reg::A5),
        // An exception skips its instruction; an interrupt does not.
        csr(CsrOp::Csrrs, Reg::SP, Csr::Mcause, Reg::ZERO),
        Instruction::B3 {
            rs1: Reg::SP,
            rs2: Reg::ZERO,
            off_n: imm(5),
            off_z: imm(1),
            off_p: imm(1),
        },
        csr(CsrOp::Csrrs, Reg::SP, Csr::Mepc, Reg::ZERO),
        addi(Reg::SP, Reg::SP, 3),
        csr(CsrOp::Csrrw, Reg::ZERO, Csr::Mepc, Reg::SP),
        Instruction::Jal {
            rd: Reg::ZERO,
            imm: imm(6),
        },
        // After an interrupt, TIMECMP = TIME + a period.
        timer[0],
        timer[1],
        Instruction::Load {
            op: LoadOp::Lw,
            rd: Reg::SP,
            rs1: Reg::A5,
            imm: imm(0),
        },
        addi(Reg::SP, Reg::SP, period),
        Instruction::Store {
            op: StoreOp::Sw,
            rs2: Reg::SP,
            rs1: Reg::A5,
            imm: imm(3),
        },
        csr(CsrOp::Csrrs, Reg::A5, Csr::Mscratch, Reg::ZERO),
        Instruction::Mret,
    ]
}

/// The firmware of one trial. The handler comes first, so that its address
/// is known. The rest sets it, starts the timer, maps every address to
/// itself, and enters the random body in a random mode.
fn program(rng: &mut Rng) -> Image {
    let mut code = handler(20 + rng.below(400) as i64);
    let entry = BASE + 3 * code.len() as i64;
    let set = |code: &mut Vec<Instruction>, c: Csr, v: i64| {
        code.extend(li(Reg::T0, v));
        code.push(csr(CsrOp::Csrrw, Reg::ZERO, c, Reg::T0));
    };
    set(&mut code, Csr::Mtvec, BASE);
    set(&mut code, Csr::Mie, 81); // trit 4, the M timer
    // The first interrupt; the handler asks for the others.
    code.extend(li(Reg::T0, 150 + rng.below(300) as i64));
    code.extend(li(Reg::A5, -4374));
    code.push(Instruction::Store {
        op: StoreOp::Sw,
        rs2: Reg::T0,
        rs1: Reg::A5,
        imm: imm(3),
    });
    // A superpage maps every address near 0 to itself, from a table in
    // page 18. In U its page needs `U`, so the flag follows the mode.
    let mode = rng.pick(&[-1, 0, 1]); // U, S, M
    let leaf = 2956 + if mode == -1 { 81 } else { 0 };
    code.extend(li(Reg::T0, leaf));
    code.extend(li(Reg::T1, 40_458));
    code.push(Instruction::Store {
        op: StoreOp::Sw,
        rs2: Reg::T0,
        rs1: Reg::T1,
        imm: imm(0),
    });
    if rng.below(4) > 0 {
        set(&mut code, Csr::Satp, 2_541_865_828_347);
    }
    // MPP = the mode, MPIE = 1, so interrupts are on after MRET. FS is off, on or
    // changed; with it off every instruction of extension "F" is skipped.
    let fs = rng.pick(&[-1, -1, 0, 1]) * 59_049;
    set(&mut code, Csr::Mstatus, fs + mode * 2187 + 81);
    let after = code.len() + 2 + 1 + 2 * 11 + 1;
    let body = BASE + 3 * after as i64;
    set(&mut code, Csr::Mepc, body + 3 * rng.below(20) as i64);
    let inside = |rng: &mut Rng| body + 3 * rng.below(BODY as u64) as i64;
    let starts = [
        (Reg::GP, inside(rng)),
        (Reg::TP, inside(rng)),
        (Reg::A1, 45_000),
        (Reg::A2, 45_927), // a page starts here
        // Often the timer; not always, since a store to TIMECMP may put the
        // next interrupt off for good.
        (Reg::A3, rng.pick(&[-4374, 46_000, 52_488])),
        (Reg::A4, rng.pick(&[-2187, -8748, 45_000, 58_000])),
        // An instruction, for stores into code.
        (Reg::S0, instruction(rng).encode().value()),
        (Reg::A0, rng.within(1000)),
        (Reg::T2, rng.within(1_000_000_000)),
        (Reg::RA, inside(rng)),
    ];
    for (r, v) in starts {
        code.extend(li(r, v));
    }
    code.extend(li(Reg::T0, 7));
    code.push(Instruction::Mret);
    assert_eq!(code.len(), after, "the address of the body");
    while code.len() < after + BODY {
        if rng.below(12) == 0 {
            code.extend(copy_near(rng));
        } else {
            code.push(instruction(rng));
        }
    }
    code.truncate(after + BODY);
    // Past the end, back to the start.
    code.push(Instruction::Jal {
        rd: Reg::ZERO,
        imm: imm(-(BODY as i64)),
    });
    let mut text = format!(
        "TRIUNE-IMAGE 1\nentry {}\nsegment 0h1000\n",
        Hept(entry.into())
    );
    for i in &code {
        writeln!(text, "w {}", Hept(i.encode().into())).expect("a string");
    }
    text.parse().expect("an image")
}

fn boot(firmware: &Image) -> TestSystem {
    let config = Config {
        ram_size: MIN_RAM_SIZE,
    };
    let input = Cursor::new(b"some input".to_vec());
    let mut system = System::boot(config, firmware, None, input, Vec::new()).expect("boots");
    let disk = Cursor::new(vec![0; 2 * BLOCK_OCTETS as usize]);
    system.attach_disk(Disk::new(Box::new(disk)).expect("a disk"));
    system
}

/// Runs one instruction at a time until `limit`.
fn step_to(system: &mut TestSystem, limit: u64) -> Stop {
    while system.steps() < limit {
        if let Some(stop) = system.step().expect("no host I/O error") {
            return stop;
        }
    }
    Stop::StepLimit
}

/// Checks that the two machines are the same.
fn compare(a: &TestSystem, b: &TestSystem, what: &str) {
    assert_eq!(a.steps(), b.steps(), "{what}: steps");
    assert_eq!(a.hart().pc(), b.hart().pc(), "{what}: pc");
    assert_eq!(a.hart().regs, b.hart().regs, "{what}: registers");
    assert!(a.hart() == b.hart(), "{what}: the state of the hart");
    assert!(
        a.board().ram.as_slice() == b.board().ram.as_slice(),
        "{what}: RAM"
    );
    for device in [
        -4374, -4371, -8748, -8745, -10_935, -10_932, -10_926, -15_294,
    ] {
        let at = Word::new(device).expect("a word");
        assert_eq!(a.board().read_word(at), b.board().read_word(at), "{what}");
    }
    let (a, b) = (a.board().console.output(), b.board().console.output());
    assert_eq!(*a, *b, "{what}: the console");
}

#[test]
fn run_agrees_with_step() {
    let trials = std::env::var("BLOCK_TRIALS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(TRIALS);
    let (mut finished, mut interrupted, mut rewritten) = (0, 0, 0);
    for trial in 0..trials {
        let mut rng = Rng(trial);
        let firmware = program(&mut rng);
        let (mut fast, mut slow) = (boot(&firmware), boot(&firmware));
        let mut limit = 0;
        while limit < STEPS {
            limit += 1 + rng.below(700);
            let a = fast.run(Some(limit)).expect("no host I/O error");
            let b = step_to(&mut slow, limit);
            let what = format!("trial {trial}, by instruction {limit}");
            assert_eq!(a, b, "{what}");
            compare(&fast, &slow, &what);
            if a != Stop::StepLimit {
                break;
            }
        }
        let time = fast.board().read_word(Word::new(-4374).expect("a word"));
        finished += u64::from(limit >= STEPS);
        interrupted += u64::from(time.expect("TIME").value() > fast.steps() as i64);
        let (now, before) = (fast.board().ram.as_slice(), boot(&firmware));
        let code = 0..3 * 400;
        rewritten += u64::from(now[code.clone()] != before.board().ram.as_slice()[code]);
    }
    println!(
        "{trials} programs: {finished} ran to the end, {interrupted} took interrupts, \
         {rewritten} changed their code"
    );
    // The programs must live long, be interrupted and change themselves, or
    // they test little.
    for count in [finished, interrupted, rewritten] {
        assert!(count * 2 > trials, "only {count} of {trials}");
    }
}

/// The limits of `run` fall on exact instructions, also inside a block.
#[test]
fn run_stops_at_every_limit() {
    let firmware = program(&mut Rng(1));
    let mut slow = boot(&firmware);
    let mut fast = boot(&firmware);
    for limit in 1..500 {
        assert_eq!(fast.run(Some(limit)).unwrap(), step_to(&mut slow, limit));
        compare(&fast, &slow, &format!("instruction {limit}"));
    }
}
