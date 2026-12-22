//! Instruction encoding and strict decoding (spec chapter 4, §5.1, §7.8).
//!
//! Decoding is strict: an unassigned opcode, a non-zero unused field or a
//! reserved width code is rejected. As a result [`Instruction::decode`] and
//! [`Instruction::encode`] are inverse bijections between the valid words and
//! the [`Instruction`] values, which the tests check on random words.

use core::fmt;

use crate::instruction::{
    CsrOp, DivMode, DivOp, Imm15, Imm18, ImmOp, Instruction, LoadOp, Offset, RealOp, RegOp,
    StoreOp, UpperOp, Width,
};
use crate::notation::Hept;
use crate::opcode::{OP_TRITS, Opcode};
use crate::privileged::Csr;
use crate::real::Format;
use crate::reg::{FReg, Reg};
use crate::ternary::{Word, pow3, split, split_64};

/// A field of the instruction word, for error reporting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    /// Slot A, t6–t8.
    A,
    /// Slot B, t9–t11.
    B,
    /// Slot C, t12–t14.
    C,
    /// The function field, t15–t26.
    Fn,
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::A => "slot A",
            Self::B => "slot B",
            Self::C => "slot C",
            Self::Fn => "fn",
        })
    }
}

/// Why a word is not a valid instruction. Every case raises *illegal-instruction*.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DecodeError {
    /// The `op` field holds an unassigned opcode (including `0h00`).
    UnassignedOpcode(i16),
    /// A field the instruction does not use is not zero.
    NonZeroField(Field),
    /// The `fn` field holds a reserved width code or rounding mode.
    ReservedFunction(i64),
    /// A CSR instruction names a register that is not assigned (spec §7.8).
    UnassignedCsr(i64),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::UnassignedOpcode(op) => {
                write!(f, "unassigned opcode {} (= {op})", Hept(op.into()))
            }
            Self::NonZeroField(field) => write!(f, "unused field {field} is not zero"),
            Self::ReservedFunction(code) => write!(f, "reserved fn value {code}"),
            Self::UnassignedCsr(n) => write!(f, "unassigned CSR {} (= {n})", Hept(n.into())),
        }
    }
}

impl std::error::Error for DecodeError {}

/// The raw fields of a word, cut out with balanced remainders.
struct Fields {
    op: i16,
    a: Reg,
    b: Reg,
    c: Reg,
    fn_: i64,
    imm15: i64,
    imm18: i64,
    offsets: [i64; 3],
}

fn reg(field: i128) -> Reg {
    // A 3-trit field is always in −13 … +13.
    Reg::new(field as i8).expect("a 3-trit field selects a register")
}

impl Fields {
    fn of(word: Word) -> Self {
        let (above_op, op) = split(word.into(), OP_TRITS);
        let (imm18, a) = split(above_op, 3);
        let (imm15, b) = split(imm18, 3);
        let (fn_, c) = split(imm15, 3);
        let (rest, off_n) = split(imm15, 5);
        let (off_p, off_z) = split(rest, 5);
        // Every field is narrower than its target type.
        Self {
            op: op as i16,
            a: reg(a),
            b: reg(b),
            c: reg(c),
            fn_: fn_ as i64,
            imm15: imm15 as i64,
            imm18: imm18 as i64,
            offsets: [off_n as i64, off_z as i64, off_p as i64],
        }
    }

    fn require_zero(&self, fields: &[Field]) -> Result<(), DecodeError> {
        for &field in fields {
            let zero = match field {
                Field::A => self.a == Reg::ZERO,
                Field::B => self.b == Reg::ZERO,
                Field::C => self.c == Reg::ZERO,
                Field::Fn => self.fn_ == 0,
            };
            if !zero {
                return Err(DecodeError::NonZeroField(field));
            }
        }
        Ok(())
    }

    /// The format in t18 and the third source in t15–t17 (spec §13.5).
    fn real(&self) -> Result<(Format, FReg), DecodeError> {
        let (format, fs3) = split_64(self.fn_, 3);
        let format = match format {
            0 => Format::F54,
            1 => Format::F27,
            _ => return Err(DecodeError::ReservedFunction(self.fn_)),
        };
        Ok((format, FReg::new(fs3 as i8).expect("a 3-trit field")))
    }

    /// The format of an instruction with no third source.
    fn format(&self) -> Result<Format, DecodeError> {
        match self.real()? {
            (format, FReg::ZERO) => Ok(format),
            _ => Err(DecodeError::ReservedFunction(self.fn_)),
        }
    }

    fn mode(&self) -> Result<DivMode, DecodeError> {
        DivMode::from_trit(self.fn_).ok_or(DecodeError::ReservedFunction(self.fn_))
    }

    fn width(&self) -> Result<Width, DecodeError> {
        Width::from_code(self.fn_).ok_or(DecodeError::ReservedFunction(self.fn_))
    }

    fn imm15(&self) -> Imm15 {
        Imm15::new(self.imm15).expect("imm15 has 15 trits")
    }

    fn imm18(&self) -> Imm18 {
        Imm18::new(self.imm18).expect("imm18 has 18 trits")
    }
}

impl Instruction {
    /// Decodes one instruction word.
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] when the word must raise *illegal-instruction*.
    #[expect(clippy::too_many_lines, reason = "a flat dispatch over the opcode map")]
    pub fn decode(word: Word) -> Result<Self, DecodeError> {
        let f = Fields::of(word);
        let op = Opcode::from_value(f.op).ok_or(DecodeError::UnassignedOpcode(f.op))?;
        let (rd, rs1, rs2) = (f.a, f.b, f.c);
        let [fd, fs1, fs2] = [rd, rs1, rs2].map(freg);

        if let Some(op) = RegOp::from_opcode(op) {
            f.require_zero(&[Field::Fn])?;
            return Ok(Self::Reg { op, rd, rs1, rs2 });
        }
        if let Some(op) = ImmOp::from_opcode(op) {
            return Ok(Self::Imm {
                op,
                rd,
                rs1,
                imm: f.imm15(),
            });
        }
        if let Some(op) = LoadOp::from_opcode(op) {
            return Ok(Self::Load {
                op,
                rd,
                rs1,
                imm: f.imm15(),
            });
        }
        if let Some(op) = StoreOp::from_opcode(op) {
            return Ok(Self::Store {
                op,
                rs2: f.a,
                rs1,
                imm: f.imm15(),
            });
        }
        if let Some(op) = DivOp::from_opcode(op) {
            return Ok(Self::Div {
                op,
                mode: f.mode()?,
                rd,
                rs1,
                rs2,
            });
        }
        if let Some(op) = CsrOp::from_opcode(op) {
            let csr = Csr::from_number(f.imm15).ok_or(DecodeError::UnassignedCsr(f.imm15))?;
            return Ok(Self::Csr { op, rd, csr, rs1 });
        }
        if let Some(op) = UpperOp::from_opcode(op) {
            return Ok(Self::Upper {
                op,
                rd,
                imm: f.imm18(),
            });
        }
        if let Some(op) = RealOp::from_opcode(op) {
            return Ok(Self::Real {
                op,
                format: f.format()?,
                fd,
                fs1,
                fs2,
            });
        }
        Ok(match op {
            Opcode::Fma => {
                let (format, fs3) = f.real()?;
                Self::Fma {
                    format,
                    fd,
                    fs1,
                    fs2,
                    fs3,
                }
            }
            Opcode::Fsqrt => {
                f.require_zero(&[Field::C])?;
                Self::Fsqrt {
                    format: f.format()?,
                    fd,
                    fs1,
                }
            }
            Opcode::Fcmp => {
                f.require_zero(&[Field::Fn])?;
                Self::Fcmp { rd, fs1, fs2 }
            }
            Opcode::Ftow => {
                f.require_zero(&[Field::C])?;
                Self::Ftow {
                    mode: f.mode()?,
                    rd,
                    fs1,
                }
            }
            Opcode::Wtof => {
                f.require_zero(&[Field::C])?;
                Self::Wtof {
                    format: f.format()?,
                    fd,
                    rs1,
                }
            }
            Opcode::Flw | Opcode::Fld => Self::LoadReal {
                format: if op == Opcode::Flw {
                    Format::F27
                } else {
                    Format::F54
                },
                fd,
                rs1,
                imm: f.imm15(),
            },
            Opcode::Fsw | Opcode::Fsd => Self::StoreReal {
                format: if op == Opcode::Fsw {
                    Format::F27
                } else {
                    Format::F54
                },
                fs2: fd,
                rs1,
                imm: f.imm15(),
            },
            Opcode::Wrap => {
                f.require_zero(&[Field::C])?;
                Self::Wrap {
                    width: f.width()?,
                    rd,
                    rs1,
                }
            }
            Opcode::Bmul => Self::Bmul {
                width: f.width()?,
                rd,
                rs1,
                rs2,
            },
            Opcode::Bmulh => {
                let width = f.width()?;
                if width.is_signed() {
                    return Err(DecodeError::ReservedFunction(f.fn_));
                }
                Self::Bmulh {
                    width,
                    rd,
                    rs1,
                    rs2,
                }
            }
            Opcode::Jal => Self::Jal { rd, imm: f.imm18() },
            Opcode::Jalr => Self::Jalr {
                rd,
                rs1,
                imm: f.imm15(),
            },
            Opcode::B3 => {
                let [n, z, p] = f
                    .offsets
                    .map(|o| Offset::new(o).expect("offsets have 5 trits"));
                Self::B3 {
                    rs1: f.a,
                    rs2: f.b,
                    off_n: n,
                    off_z: z,
                    off_p: p,
                }
            }
            Opcode::LrW => {
                f.require_zero(&[Field::C, Field::Fn])?;
                Self::LrW { rd, rs1 }
            }
            Opcode::ScW => {
                f.require_zero(&[Field::Fn])?;
                Self::ScW { rd, rs1, rs2 }
            }
            Opcode::SfenceVma => {
                f.require_zero(&[Field::A, Field::C, Field::Fn])?;
                Self::SfenceVma { rs1 }
            }
            Opcode::Ecall => {
                f.require_zero(&[Field::A, Field::B, Field::C, Field::Fn])?;
                Self::Ecall
            }
            Opcode::Ebreak | Opcode::Sret | Opcode::Mret | Opcode::Wfi => {
                f.require_zero(&[Field::A, Field::B, Field::C, Field::Fn])?;
                match op {
                    Opcode::Ebreak => Self::Ebreak,
                    Opcode::Sret => Self::Sret,
                    Opcode::Mret => Self::Mret,
                    _ => Self::Wfi,
                }
            }
            // Every other opcode was handled by an operation enum above.
            _ => unreachable!("opcode {op:?} has no decoder"),
        })
    }

    /// Encodes the instruction as a word. Every `Instruction` has exactly one encoding.
    #[must_use]
    pub fn encode(&self) -> Word {
        let op = self.opcode();
        let v = match *self {
            Self::Reg { rd, rs1, rs2, .. } | Self::ScW { rd, rs1, rs2 } => r(op, rd, rs1, rs2, 0),
            Self::Imm { rd, rs1, imm, .. }
            | Self::Load { rd, rs1, imm, .. }
            | Self::Jalr { rd, rs1, imm } => i(op, rd, rs1, imm),
            Self::Store { rs2, rs1, imm, .. } => i(op, rs2, rs1, imm),
            Self::Div {
                mode, rd, rs1, rs2, ..
            } => r(op, rd, rs1, rs2, mode.trit().into()),
            Self::Wrap { width, rd, rs1 } => r(op, rd, rs1, Reg::ZERO, width.code()),
            Self::Bmul {
                width,
                rd,
                rs1,
                rs2,
            }
            | Self::Bmulh {
                width,
                rd,
                rs1,
                rs2,
            } => r(op, rd, rs1, rs2, width.code()),
            Self::Jal { rd, imm } | Self::Upper { rd, imm, .. } => u(op, rd, imm),
            Self::B3 {
                rs1,
                rs2,
                off_n,
                off_z,
                off_p,
            } => {
                base(op, rs1)
                    + pow3(9) * i128::from(rs2.field())
                    + pow3(12) * i128::from(off_n.value())
                    + pow3(17) * i128::from(off_z.value())
                    + pow3(22) * i128::from(off_p.value())
            }
            Self::Csr { rd, csr, rs1, .. } => i(
                op,
                rd,
                rs1,
                Imm15::new(csr.number().into()).expect("a CSR number fits imm15"),
            ),
            Self::LrW { rd, rs1 } => r(op, rd, rs1, Reg::ZERO, 0),
            Self::Real {
                format,
                fd,
                fs1,
                fs2,
                ..
            } => real(op, format, [fd, fs1, fs2, FReg::ZERO]),
            Self::Fma {
                format,
                fd,
                fs1,
                fs2,
                fs3,
            } => real(op, format, [fd, fs1, fs2, fs3]),
            Self::Fsqrt { format, fd, fs1 } => real(op, format, [fd, fs1, FReg::ZERO, FReg::ZERO]),
            Self::Fcmp { rd, fs1, fs2 } => r(op, rd, slot(fs1), slot(fs2), 0),
            Self::Ftow { mode, rd, fs1 } => r(op, rd, slot(fs1), Reg::ZERO, mode.trit().into()),
            Self::Wtof { format, fd, rs1 } => {
                r(op, slot(fd), rs1, Reg::ZERO, 27 * i64::from(format.trit()))
            }
            Self::LoadReal {
                fd: a, rs1, imm, ..
            }
            | Self::StoreReal {
                fs2: a, rs1, imm, ..
            } => i(op, slot(a), rs1, imm),
            Self::SfenceVma { rs1 } => r(op, Reg::ZERO, rs1, Reg::ZERO, 0),
            Self::Ecall | Self::Ebreak | Self::Sret | Self::Mret | Self::Wfi => base(op, Reg::ZERO),
        };
        Word::new(v).expect("every instruction fits a word")
    }
}

/// The register of real numbers that a slot selects, and the other way about.
fn freg(slot: Reg) -> FReg {
    FReg::new(slot.field()).expect("as many of each kind")
}

fn slot(r: FReg) -> Reg {
    Reg::new(r.field()).expect("as many of each kind")
}

fn real(op: Opcode, format: Format, [a, b, c, third]: [FReg; 4]) -> i128 {
    let fn_ = i64::from(third.field()) + 27 * i64::from(format.trit());
    r(op, slot(a), slot(b), slot(c), fn_)
}

fn base(op: Opcode, a: Reg) -> i128 {
    i128::from(op.value()) + pow3(6) * i128::from(a.field())
}

fn r(op: Opcode, a: Reg, b: Reg, c: Reg, fn_: i64) -> i128 {
    base(op, a)
        + pow3(9) * i128::from(b.field())
        + pow3(12) * i128::from(c.field())
        + pow3(15) * i128::from(fn_)
}

fn i(op: Opcode, a: Reg, b: Reg, imm: Imm15) -> i128 {
    base(op, a) + pow3(9) * i128::from(b.field()) + pow3(12) * i128::from(imm.value())
}

fn u(op: Opcode, a: Reg, imm: Imm18) -> i128 {
    base(op, a) + pow3(9) * i128::from(imm.value())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notation::parse_int;

    fn word(s: &str) -> Word {
        Word::new(parse_int(s).unwrap()).unwrap()
    }

    /// Words and their disassembly, from the worked examples of spec §5.12,
    /// §6.13 and §9.5.
    const SPEC_EXAMPLES: &[(&str, &str)] = &[
        ("0hBZ1", "ADDI t0, zero, 0"),
        ("0h31940543", "B3 a0, zero, +4, +4, +1"),
        ("0h5BB11", "ADD t0, t0, a0"),
        ("0hZ55Z1", "ADDI a0, a0, -1"),
        ("0hX041", "JAL zero, -3"),
        ("0hB5Z1", "ADDI a0, t0, 0"),
        ("0h1042", "JALR zero, ra, 0"),
        ("0h6NZZB51", "LUI t0, 110051"),
        ("0h39YBBZ1", "ADDI t0, t0, 2428"),
        ("0h15MD51", "LUI t2, 852"),
        ("0hBM8DDZ1", "ADDI t2, t2, 7703"),
        ("0h32970643", "B3 a1, zero, +7, +7, +1"),
        ("0h5C71", "LO8U t1, 0(a0)"),
        ("0hCBB63", "BXOR t0, t0, t1"),
        ("0h15DBB66", "BMULU t0, t0, t2, 32"),
        ("0h155Z1", "ADDI a0, a0, 1"),
        ("0hZ66Z1", "ADDI a1, a1, -1"),
        ("0hU041", "JAL zero, -6"),
        ("0h20AZ1", "ADDI a5, zero, 2"),
        ("0h105Z1", "ADDI a0, zero, 1"),
        ("0h652", "AUIPC a1, 0"),
        ("0h1U66Z1", "ADDI a1, a1, 21"),
        ("0h1L07Z1", "ADDI a2, zero, 14"),
        ("0h91", "ECALL"),
        ("0h10AZ1", "ADDI a5, zero, 1"),
        ("0h5Z1", "ADDI a0, zero, 0"),
    ];

    #[test]
    fn decodes_spec_examples() {
        for &(hept, asm) in SPEC_EXAMPLES {
            let w = word(hept);
            let inst = Instruction::decode(w).unwrap_or_else(|e| panic!("{hept}: {e}"));
            assert_eq!(inst.to_string(), asm, "{hept}");
            assert_eq!(inst.encode(), w, "{hept}");
        }
    }

    #[test]
    fn csr_instructions_round_trip() {
        // CSRRW sp, mscratch, sp (spec §7.10).
        let inst = Instruction::Csr {
            op: CsrOp::Csrrw,
            rd: Reg::SP,
            csr: Csr::Mscratch,
            rs1: Reg::SP,
        };
        assert_eq!(Instruction::decode(inst.encode()), Ok(inst));
        assert_eq!(inst.to_string(), "CSRRW sp, mscratch, sp");
        // A read-only CSR with a negative number.
        let inst = Instruction::Csr {
            op: CsrOp::Csrrs,
            rd: Reg::A0,
            csr: Csr::Cycle,
            rs1: Reg::ZERO,
        };
        assert_eq!(Instruction::decode(inst.encode()), Ok(inst));
        assert_eq!(inst.to_string(), "CSRRS a0, cycle, zero");
        for inst in [Instruction::Sret, Instruction::Mret, Instruction::Wfi] {
            assert_eq!(Instruction::decode(inst.encode()), Ok(inst));
        }
    }

    #[test]
    fn chapter_8_instructions_round_trip() {
        // The atomic increment of spec §8.11.
        let lr = Instruction::LrW {
            rd: Reg::T0,
            rs1: Reg::A0,
        };
        let sc = Instruction::ScW {
            rd: Reg::T1,
            rs1: Reg::A0,
            rs2: Reg::T0,
        };
        let fence = Instruction::SfenceVma { rs1: Reg::ZERO };
        for inst in [lr, sc, fence] {
            assert_eq!(Instruction::decode(inst.encode()), Ok(inst));
        }
        assert_eq!(lr.to_string(), "LR.W t0, (a0)");
        assert_eq!(sc.to_string(), "SC.W t1, t0, (a0)");
        assert_eq!(fence.to_string(), "SFENCE.VMA zero");
        // SC.W keeps the value in slot C: 3¹² × field(t0).
        assert_eq!(
            sc.encode().value(),
            -213 + 729 * i64::from(Reg::T1.field())
                + 19683 * i64::from(Reg::A0.field())
                + 531_441 * i64::from(Reg::T0.field())
        );
    }

    #[test]
    fn width_codes_and_modes() {
        // WRAPS a0, a0, 8: width code −8.
        let inst = Instruction::Wrap {
            width: Width::signed(8).unwrap(),
            rd: Reg::A0,
            rs1: Reg::A0,
        };
        assert_eq!(Instruction::decode(inst.encode()), Ok(inst));
        assert_eq!(inst.to_string(), "WRAPS a0, a0, 8");
        let div = Instruction::Div {
            op: DivOp::Rem,
            mode: DivMode::Floor,
            rd: Reg::A0,
            rs1: Reg::A1,
            rs2: Reg::A2,
        };
        assert_eq!(Instruction::decode(div.encode()), Ok(div));
        assert_eq!(div.to_string(), "REM.F a0, a1, a2");
    }

    #[test]
    fn strict_decoding_rejects_reserved_encodings() {
        use DecodeError::*;
        let decode = |v: i128| Instruction::decode(Word::new(v).unwrap());
        assert_eq!(
            decode(0),
            Err(UnassignedOpcode(0)),
            "the all-zero word is illegal"
        );
        // ADD with fn = 1.
        assert_eq!(decode(28 + pow3(15)), Err(NonZeroField(Field::Fn)));
        // ECALL with slot A = 1.
        assert_eq!(decode(244 + pow3(6)), Err(NonZeroField(Field::A)));
        // DIV with fn = 3 (t16 set).
        assert_eq!(decode(32 + 3 * pow3(15)), Err(ReservedFunction(3)));
        // WRAP with width 0, width 33, and a non-zero slot C.
        assert_eq!(decode(167), Err(ReservedFunction(0)));
        assert_eq!(decode(167 + 33 * pow3(15)), Err(ReservedFunction(33)));
        assert_eq!(
            decode(167 + pow3(12) + 8 * pow3(15)),
            Err(NonZeroField(Field::C))
        );
        // BMULH with a signed width.
        assert_eq!(decode(169 - 8 * pow3(15)), Err(ReservedFunction(-8)));
        // CSRRW with CSR number 0, which is not assigned, and MRET with slot A = 1.
        assert_eq!(decode(246), Err(UnassignedCsr(0)));
        assert_eq!(decode(250 + pow3(6)), Err(NonZeroField(Field::A)));
        // LR.W with slot C = 1, SFENCE.VMA with slot A = 1.
        assert_eq!(decode(219 + pow3(12)), Err(NonZeroField(Field::C)));
        assert_eq!(decode(252 + pow3(6)), Err(NonZeroField(Field::A)));
    }

    /// A small deterministic generator (xorshift64*), so the test needs no crates.
    fn random_words(seed: u64) -> impl Iterator<Item = Word> {
        let mut state = seed;
        core::iter::from_fn(move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            let r = state.wrapping_mul(0x2545_f491_4f6c_dd1d);
            Some(Word::wrapping(i128::from(r)))
        })
    }

    #[test]
    fn decode_and_encode_are_inverse() {
        let mut valid = 0;
        for w in random_words(0x7215_E000).take(200_000) {
            // Force a random but assigned opcode half of the time, so that
            // every format is exercised.
            let w = if w.value() % 2 == 0 {
                let ops = Opcode::ALL;
                let op = ops[(w.value().unsigned_abs() as usize / 2) % ops.len()];
                let (high, _) = split(w.into(), OP_TRITS);
                Word::new(high * pow3(OP_TRITS) + i128::from(op.value())).unwrap()
            } else {
                w
            };
            if let Ok(inst) = Instruction::decode(w) {
                assert_eq!(inst.encode(), w, "{inst}");
                valid += 1;
            }
        }
        assert!(valid > 10_000, "only {valid} valid words were generated");
    }
}
