//! Differential testing: TVM and the reference model execute the same
//! random instructions from the same random states, and must agree on
//! every register, `pc`, every tryte of memory and every exception.
//!
//! TVM computes on host integers and the model on trits, so a disagreement
//! points at a bug in one of them, or at a case the specification leaves
//! unclear. Each trial is one instruction; the generator is seeded, so a
//! failure is reproducible from the trial number it prints.

use tisa::instruction::{
    DivMode, DivOp, Imm, ImmOp, LoadOp, Offset, RealOp, RegOp, StoreOp, UpperOp,
};
use tisa::privileged::{Csr, status};
use tisa::real::{F54, Format};
use tisa::ternary::{max_value, pow3};
use tisa::{FReg, Instruction, Reg, Tryte, Word};
use tref::machine::Machine as Model;
use tvm::bus::{Bus, Ram};
use tvm::hart::Hart;

/// The first address of memory: 0h1000 (= 19683), as in the minimal environment.
const BASE: i64 = 19_683;
/// Memory size in trytes: 27 words.
const SIZE: usize = 81;
/// How many random instructions to compare, unless the environment variable
/// `TREF_TRIALS` says otherwise: `TREF_TRIALS=1000000 cargo test --release -p tref`.
const TRIALS: u64 = 20_000;

/// `SplitMix64`: a small, seeded generator, so the crates need no dependency.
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

    /// A uniform integer in −max … max.
    fn balanced(&mut self, max: i128) -> i128 {
        i128::from(self.below((2 * max + 1) as u64)) - max
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as u64) as usize]
    }
}

fn w(v: i128) -> Word {
    Word::new(v).expect("in range")
}

/// A register value: edges of the range, powers of three, addresses in and
/// around memory, small numbers or anything at all.
fn value(rng: &mut Rng) -> Word {
    let max = max_value(27);
    match rng.below(6) {
        0 => {
            let k = rng.below(27) as u32;
            let p = pow3(k);
            w(rng
                .pick(&[p, -p, p + 1, p - 1, -p + 1, -p - 1, p / 2, -p / 2])
                .clamp(-max, max))
        }
        1 => w(rng.pick(&[0, 1, -1, 2, -2, 13, -13, max, -max, max - 1, -max + 1])),
        2 => w(i128::from(BASE) + rng.balanced(SIZE as i128 + 6) + SIZE as i128 / 2),
        3 => w(rng.balanced(40)),
        _ => w(rng.balanced(max)),
    }
}

/// An immediate of `TRITS` trits, often at its edges or small.
fn imm<const TRITS: u32>(rng: &mut Rng) -> Imm<TRITS> {
    let max = max_value(TRITS);
    let v = match rng.below(4) {
        0 => rng
            .pick(&[0, 1, -1, max, -max, 27, -27, 26, -26])
            .clamp(-max, max),
        1 => rng.balanced(max.min(100)),
        _ => rng.balanced(max),
    };
    Imm::new(v as i64).expect("in range")
}

fn reg(rng: &mut Rng) -> Reg {
    Reg::new(rng.balanced(13) as i8).expect("a register field")
}

/// A real number: often of a size with the others, so that they meet.
fn number(rng: &mut Rng) -> F54 {
    let one = 4921 * pow3(45);
    let high = |rng: &mut Rng, max| w(rng.balanced(max));
    match rng.below(6) {
        0 => F54::from_words(value(rng), value(rng)),
        1 => rng.pick(&[F54::INFINITY, -F54::INFINITY, F54::NAN, F54::ZERO]),
        2 => F54::from_f27(value(rng)),
        _ => {
            let near = one + rng.balanced(3) * pow3(45);
            let v = F54::from_integer(near).expect("in range").to_words().0;
            let v = v.wrapping_add(rng.balanced(max_value(20)) as i64);
            let r = F54::from_words(v, high(rng, max_value(27)));
            if rng.below(2) == 0 { r } else { -r }
        }
    }
}

/// A random instruction of extension "F" (spec chapter 13).
fn real(rng: &mut Rng) -> Instruction {
    let mut freg = || FReg::new(rng.balanced(13) as i8).expect("a register field");
    let (fd, fs1, fs2, fs3) = (freg(), freg(), freg(), freg());
    let (rd, rs1) = (reg(rng), reg(rng));
    let format = rng.pick(&[Format::F27, Format::F54]);
    match rng.below(10) {
        0..=2 => Instruction::Real {
            op: rng.pick(RealOp::ALL),
            format,
            fd,
            fs1,
            fs2,
        },
        3 => Instruction::Fma {
            format,
            fd,
            fs1,
            fs2,
            fs3,
        },
        4 => Instruction::Fsqrt { format, fd, fs1 },
        5 => Instruction::Fcmp { rd, fs1, fs2 },
        6 => Instruction::Ftow {
            mode: rng.pick(&[DivMode::Truncate, DivMode::Nearest, DivMode::Floor]),
            rd,
            fs1,
        },
        7 => Instruction::Wtof { format, fd, rs1 },
        8 => Instruction::LoadReal {
            format,
            fd,
            rs1,
            imm: imm(rng),
        },
        _ => Instruction::StoreReal {
            format,
            fs2,
            rs1,
            imm: imm(rng),
        },
    }
}

/// A random instruction of the base set (spec chapter 5) or of extension "F".
fn instruction(rng: &mut Rng) -> Instruction {
    let base = |op: tisa::Opcode| !op.is_extension_b();
    let reg_ops: Vec<RegOp> = RegOp::ALL
        .iter()
        .copied()
        .filter(|o| base(o.opcode()))
        .collect();
    let imm_ops: Vec<ImmOp> = ImmOp::ALL
        .iter()
        .copied()
        .filter(|o| base(o.opcode()))
        .collect();
    let (rd, rs1, rs2) = (reg(rng), reg(rng), reg(rng));
    match rng.below(14) {
        10.. => real(rng),
        0 | 1 => Instruction::Reg {
            op: rng.pick(&reg_ops),
            rd,
            rs1,
            rs2,
        },
        2 | 3 => Instruction::Imm {
            op: rng.pick(&imm_ops),
            rd,
            rs1,
            imm: imm(rng),
        },
        4 => Instruction::Div {
            op: rng.pick(DivOp::ALL),
            mode: rng.pick(&[DivMode::Truncate, DivMode::Nearest, DivMode::Floor]),
            rd,
            rs1,
            rs2,
        },
        5 => Instruction::Load {
            op: rng.pick(&[LoadOp::Lt, LoadOp::Lw]),
            rd,
            rs1,
            imm: imm(rng),
        },
        6 => Instruction::Store {
            op: rng.pick(&[StoreOp::St, StoreOp::Sw]),
            rs2,
            rs1,
            imm: imm(rng),
        },
        7 => match rng.below(3) {
            0 => Instruction::Jal { rd, imm: imm(rng) },
            _ => Instruction::Jalr {
                rd,
                rs1,
                imm: imm(rng),
            },
        },
        8 => {
            let off = |rng: &mut Rng| -> Offset { imm(rng) };
            Instruction::B3 {
                rs1,
                rs2,
                off_n: off(rng),
                off_z: off(rng),
                off_p: off(rng),
            }
        }
        _ => match rng.below(4) {
            0 => Instruction::Ecall,
            1 => Instruction::Ebreak,
            _ => Instruction::Upper {
                op: rng.pick(UpperOp::ALL),
                rd,
                imm: imm(rng),
            },
        },
    }
}

/// One trial: a random state and instruction, stepped on both machines.
fn trial(rng: &mut Rng, n: u64) {
    let base = w(BASE.into());
    let mut ram = Ram::new(base, SIZE);
    // pc is usually the first word, sometimes the last one or outside memory.
    let pc = match rng.below(8) {
        0 => w(i128::from(BASE) + SIZE as i128 - 3),
        1 => w(i128::from(BASE) - 3),
        _ => base,
    };
    let mut hart = Hart::new(pc);
    let mut model = Model::new(base, SIZE, pc);

    for i in 0..SIZE {
        let t = Tryte::new(rng.balanced(9841)).expect("a tryte");
        let addr = base.wrapping_add(i as i64);
        ram.write(addr, t).expect("backed");
        assert!(model.write(addr, t));
    }
    // A random raw word now and then, to compare illegal-instruction too;
    // one that decodes to extension "B" is replaced, since the model stops there.
    let word = if rng.below(50) == 0 {
        let raw = w(rng.balanced(max_value(27)));
        match Instruction::decode(raw) {
            Ok(i) if i.opcode().is_extension_b() => instruction(rng).encode(),
            _ => raw,
        }
    } else {
        instruction(rng).encode()
    };
    for (i, t) in word.to_trytes().into_iter().enumerate() {
        let addr = pc.wrapping_add(i as i64);
        if ram.is_backed(addr) {
            ram.write(addr, t).expect("backed");
            assert!(model.write(addr, t));
        }
    }
    for r in Reg::all() {
        let v = value(rng);
        hart.regs.set(r, v);
        model.set_reg(r, v);
    }
    for r in FReg::all() {
        let v = number(rng);
        hart.reals.set(r, v);
        model.set_real(r, v);
    }
    // Rarely off, where every instruction of extension "F" is illegal.
    let fs = rng.pick(&[0, 1, 1, 1, -1, -1, -1]);
    hart.csrs.write(Csr::Mstatus, w(fs * pow3(status::FS)));
    let fs = hart.csrs.read(Csr::Mstatus).trit(status::FS);
    model.set_fs(fs);

    let tvm = hart.step(&mut ram).map_err(|t| t.cause.name());
    let reference = model.step().map_err(|e| e.name());
    let context = format!(
        "trial {n}: {word:?} = {:?}",
        tisa::Instruction::decode(word)
    );
    assert_eq!(tvm, reference, "{context}: outcome");
    assert_eq!(hart.pc(), model.pc(), "{context}: pc");
    for r in Reg::all() {
        assert_eq!(hart.regs.get(r), model.reg(r), "{context}: register {r}");
    }
    for r in FReg::all() {
        assert_eq!(hart.reals.get(r), model.real(r), "{context}: register {r}");
    }
    let fs = hart.csrs.read(Csr::Mstatus).trit(status::FS);
    assert_eq!(fs, model.fs(), "{context}: FS");
    assert!(
        ram.as_slice().iter().copied().eq(model.memory()),
        "{context}: memory"
    );
}

#[test]
fn tvm_agrees_with_the_reference_model() {
    let mut rng = Rng(0x5452_4955_4E45); // "TRIUNE"
    let trials = std::env::var("TREF_TRIALS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(TRIALS);
    for n in 0..trials {
        trial(&mut rng, n);
    }
}
