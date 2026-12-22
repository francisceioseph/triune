//! Decoded instructions.
//!
//! An [`Instruction`] is a typed, validated view of one instruction word.
//! Fields that the encoding cannot express (an `imm15` of 10⁸, an `ADDI` with
//! an `fn` field, a width of 40 bits) cannot be represented at all, so code
//! that receives an `Instruction` never needs to re-check it.

use core::fmt;

use crate::opcode::Opcode;
use crate::privileged::Csr;
use crate::real::Format;
use crate::reg::{FReg, Reg};
use crate::ternary::{Word, max_value};

/// A balanced immediate of `TRITS` trits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Imm<const TRITS: u32>(i32);

/// The 15-trit immediate of I- and S-format instructions.
pub type Imm15 = Imm<15>;
/// The 18-trit immediate of U- and J-format instructions.
pub type Imm18 = Imm<18>;
/// A 5-trit branch offset of the B3 format, counted in instructions.
pub type Offset = Imm<5>;

impl<const TRITS: u32> Imm<TRITS> {
    /// The largest value: (3ᵀᴿᴵᵀˢ − 1) / 2.
    pub const MAX: i32 = max_value(TRITS) as i32;

    /// The immediate with value `v`, if it fits `TRITS` trits.
    #[must_use]
    pub const fn new(v: i64) -> Option<Self> {
        if v >= -(Self::MAX as i64) && v <= Self::MAX as i64 {
            // In range, so it fits i32.
            Some(Self(v as i32))
        } else {
            None
        }
    }

    /// The immediate's value.
    #[must_use]
    #[inline]
    pub const fn value(self) -> i32 {
        self.0
    }
}

impl<const TRITS: u32> From<Imm<TRITS>> for i64 {
    #[inline]
    fn from(imm: Imm<TRITS>) -> Self {
        imm.0.into()
    }
}

impl<const TRITS: u32> From<Imm<TRITS>> for Word {
    #[inline]
    fn from(imm: Imm<TRITS>) -> Self {
        // Every immediate is narrower than a word.
        Self::new(imm.0.into()).expect("an immediate fits a word")
    }
}

impl<const TRITS: u32> fmt::Display for Imm<TRITS> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// Rounding mode of `DIV` and `REM`, held in trit t15 (spec §5.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DivMode {
    /// Round toward zero (C's `/` and `%`). Trit `0`.
    Truncate,
    /// Round to nearest, ties toward zero. Trit `1`.
    Nearest,
    /// Round toward −∞ (Python's `//` and `%`). Trit `T`.
    Floor,
}

impl DivMode {
    /// The mode's trit value in t15.
    #[must_use]
    pub const fn trit(self) -> i8 {
        match self {
            Self::Truncate => 0,
            Self::Nearest => 1,
            Self::Floor => -1,
        }
    }

    /// The mode whose trit value is `t`.
    #[must_use]
    pub const fn from_trit(t: i64) -> Option<Self> {
        match t {
            0 => Some(Self::Truncate),
            1 => Some(Self::Nearest),
            -1 => Some(Self::Floor),
            _ => None,
        }
    }

    /// The assembly suffix: empty, `.N` or `.F`.
    #[must_use]
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Truncate => "",
            Self::Nearest => ".N",
            Self::Floor => ".F",
        }
    }
}

/// A binary width of extension "B": signedness and 1 … 32 bits (spec §6.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Width {
    bits: u8,
    signed: bool,
}

impl Width {
    /// The widest width a width code may give.
    pub const MAX_BITS: u8 = 32;

    /// An unsigned width of `bits` bits, if 1 ≤ `bits` ≤ 32.
    #[must_use]
    pub const fn unsigned(bits: u8) -> Option<Self> {
        Self::make(bits, false)
    }

    /// A signed width of `bits` bits, if 1 ≤ `bits` ≤ 32.
    #[must_use]
    pub const fn signed(bits: u8) -> Option<Self> {
        Self::make(bits, true)
    }

    const fn make(bits: u8, signed: bool) -> Option<Self> {
        if bits >= 1 && bits <= Self::MAX_BITS {
            Some(Self { bits, signed })
        } else {
            None
        }
    }

    /// The width given by width code `code`: +n unsigned, −n signed.
    #[must_use]
    pub const fn from_code(code: i64) -> Option<Self> {
        if code > 0 && code <= Self::MAX_BITS as i64 {
            Self::unsigned(code as u8)
        } else if code < 0 && code >= -(Self::MAX_BITS as i64) {
            Self::signed((-code) as u8)
        } else {
            None
        }
    }

    /// The width code: `bits` if unsigned, −`bits` if signed.
    #[must_use]
    pub const fn code(self) -> i64 {
        if self.signed {
            -(self.bits as i64)
        } else {
            self.bits as i64
        }
    }

    /// The number of bits, 1 … 32.
    #[must_use]
    #[inline]
    pub const fn bits(self) -> u8 {
        self.bits
    }

    /// Whether the width is signed.
    #[must_use]
    #[inline]
    pub const fn is_signed(self) -> bool {
        self.signed
    }
}

/// Declares an enum whose variants map one-to-one onto opcodes of the same name.
macro_rules! op_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[allow(missing_docs)]
        pub enum $name { $($variant),* }

        impl $name {
            /// Every operation of this kind.
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            /// The operation's opcode.
            #[must_use]
            pub const fn opcode(self) -> Opcode {
                match self { $(Self::$variant => Opcode::$variant,)* }
            }

            /// The operation with opcode `op`, if `op` is of this kind.
            #[must_use]
            pub const fn from_opcode(op: Opcode) -> Option<Self> {
                match op {
                    $(Opcode::$variant => Some(Self::$variant),)*
                    #[allow(unreachable_patterns)]
                    _ => None,
                }
            }
        }
    };
}

op_enum! {
    /// R-format operations `x[rd] ← f(x[rs1], x[rs2])` with a zero `fn` field.
    RegOp { Add, Sub, Mul, Mulh, Cmp, Sh, Tmin, Tmax, Tmul, Tsum, Tcons, Band, Bor, Bxor, Bsh }
}

op_enum! {
    /// I-format operations `x[rd] ← f(x[rs1], imm15)`.
    ImmOp { Addi, Cmpi, Shi, Tmini, Tmaxi, Tmuli, Tsumi, Tconsi, Bandi, Bori, Bxori, Bshi }
}

op_enum! {
    /// Quotient or remainder of a division.
    DivOp { Div, Rem }
}

op_enum! {
    /// Loads: base (spec §5.7) and octet loads (spec §6.9).
    LoadOp { Lt, Lw, Lo8u, Lo16u, Lo32u, Lo8s, Lo16s, Lo32s }
}

op_enum! {
    /// Stores: base (spec §5.7) and octet stores (spec §6.9).
    StoreOp { St, Sw, So8, So16, So32 }
}

op_enum! {
    /// Upper-immediate operations (spec §5.8).
    UpperOp { Lui, Auipc }
}

op_enum! {
    /// Control and status register accesses (spec §7.8).
    CsrOp { Csrrw, Csrrs, Csrrc }
}

op_enum! {
    /// Operations on two real numbers (spec §13.5).
    RealOp { Fadd, Fsub, Fmul, Fdiv }
}

impl ImmOp {
    /// The register–register operation with the same semantics.
    #[must_use]
    #[inline]
    pub const fn reg_op(self) -> RegOp {
        match self {
            Self::Addi => RegOp::Add,
            Self::Cmpi => RegOp::Cmp,
            Self::Shi => RegOp::Sh,
            Self::Tmini => RegOp::Tmin,
            Self::Tmaxi => RegOp::Tmax,
            Self::Tmuli => RegOp::Tmul,
            Self::Tsumi => RegOp::Tsum,
            Self::Tconsi => RegOp::Tcons,
            Self::Bandi => RegOp::Band,
            Self::Bori => RegOp::Bor,
            Self::Bxori => RegOp::Bxor,
            Self::Bshi => RegOp::Bsh,
        }
    }
}

/// What a load or store moves between a register and memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Access {
    /// One tryte, any value (`LT`, `ST`).
    Tryte,
    /// One word, 3 trytes, aligned to 3 (`LW`, `SW`).
    Word,
    /// `count` octets, least significant first, no alignment (extension "B").
    /// `signed` only matters for loads.
    Octets {
        /// Number of octets: 1, 2 or 4.
        count: u8,
        /// Whether a load sign-extends with `wrapS`.
        signed: bool,
    },
}

impl LoadOp {
    /// What the load reads.
    #[must_use]
    #[inline]
    pub const fn access(self) -> Access {
        match self {
            Self::Lt => Access::Tryte,
            Self::Lw => Access::Word,
            Self::Lo8u => Access::Octets {
                count: 1,
                signed: false,
            },
            Self::Lo16u => Access::Octets {
                count: 2,
                signed: false,
            },
            Self::Lo32u => Access::Octets {
                count: 4,
                signed: false,
            },
            Self::Lo8s => Access::Octets {
                count: 1,
                signed: true,
            },
            Self::Lo16s => Access::Octets {
                count: 2,
                signed: true,
            },
            Self::Lo32s => Access::Octets {
                count: 4,
                signed: true,
            },
        }
    }
}

impl StoreOp {
    /// What the store writes.
    #[must_use]
    #[inline]
    pub const fn access(self) -> Access {
        match self {
            Self::St => Access::Tryte,
            Self::Sw => Access::Word,
            Self::So8 => Access::Octets {
                count: 1,
                signed: false,
            },
            Self::So16 => Access::Octets {
                count: 2,
                signed: false,
            },
            Self::So32 => Access::Octets {
                count: 4,
                signed: false,
            },
        }
    }
}

/// One decoded TISA instruction (spec chapters 5, 6 and 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Instruction {
    /// `op rd, rs1, rs2`: arithmetic, comparison, shifts, tritwise and binary logic.
    Reg {
        /// The operation.
        op: RegOp,
        /// Destination.
        rd: Reg,
        /// First source.
        rs1: Reg,
        /// Second source.
        rs2: Reg,
    },
    /// `op rd, rs1, imm15`.
    Imm {
        /// The operation.
        op: ImmOp,
        /// Destination.
        rd: Reg,
        /// Source.
        rs1: Reg,
        /// Immediate operand.
        imm: Imm15,
    },
    /// `DIV`, `REM` and their `.N` and `.F` forms.
    Div {
        /// Quotient or remainder.
        op: DivOp,
        /// Rounding mode.
        mode: DivMode,
        /// Destination.
        rd: Reg,
        /// Dividend.
        rs1: Reg,
        /// Divisor.
        rs2: Reg,
    },
    /// `WRAPU` / `WRAPS rd, rs1, n`.
    Wrap {
        /// Target width.
        width: Width,
        /// Destination.
        rd: Reg,
        /// Source.
        rs1: Reg,
    },
    /// `BMULU` / `BMULS rd, rs1, rs2, n`.
    Bmul {
        /// Result width.
        width: Width,
        /// Destination.
        rd: Reg,
        /// First factor.
        rs1: Reg,
        /// Second factor.
        rs2: Reg,
    },
    /// `BMULH rd, rs1, rs2, n`: ⌊product / 2ⁿ⌋. The width is always unsigned.
    Bmulh {
        /// The shift *n*, 1 … 32.
        width: Width,
        /// Destination.
        rd: Reg,
        /// First factor.
        rs1: Reg,
        /// Second factor.
        rs2: Reg,
    },
    /// `op rd, imm15(rs1)`.
    Load {
        /// The load.
        op: LoadOp,
        /// Destination.
        rd: Reg,
        /// Base address.
        rs1: Reg,
        /// Offset.
        imm: Imm15,
    },
    /// `op rs2, imm15(rs1)`.
    Store {
        /// The store.
        op: StoreOp,
        /// Value to store (slot A).
        rs2: Reg,
        /// Base address (slot B).
        rs1: Reg,
        /// Offset.
        imm: Imm15,
    },
    /// `JAL rd, imm18`: offset in instructions.
    Jal {
        /// Link register.
        rd: Reg,
        /// Offset in instructions.
        imm: Imm18,
    },
    /// `JALR rd, rs1, imm15`.
    Jalr {
        /// Link register.
        rd: Reg,
        /// Target base.
        rs1: Reg,
        /// Target offset in trytes.
        imm: Imm15,
    },
    /// `B3 rs1, rs2, offN, offZ, offP`.
    B3 {
        /// Left operand.
        rs1: Reg,
        /// Right operand.
        rs2: Reg,
        /// Offset taken when `x[rs1] < x[rs2]`.
        off_n: Offset,
        /// Offset taken when `x[rs1] = x[rs2]`.
        off_z: Offset,
        /// Offset taken when `x[rs1] > x[rs2]`.
        off_p: Offset,
    },
    /// `LUI` / `AUIPC rd, imm18`.
    Upper {
        /// The operation.
        op: UpperOp,
        /// Destination.
        rd: Reg,
        /// Upper immediate, scaled by 3⁹.
        imm: Imm18,
    },
    /// `CSRRW` / `CSRRS` / `CSRRC rd, csr, rs1`.
    Csr {
        /// The access.
        op: CsrOp,
        /// Receives the old value.
        rd: Reg,
        /// The register to read and write.
        csr: Csr,
        /// The value or the mask.
        rs1: Reg,
    },
    /// `LR.W rd, (rs1)` (spec §8.11).
    LrW {
        /// Destination.
        rd: Reg,
        /// Address.
        rs1: Reg,
    },
    /// `SC.W rd, rs2, (rs1)` (spec §8.11).
    ScW {
        /// Receives 0 on success, 1 on failure.
        rd: Reg,
        /// Address (slot B).
        rs1: Reg,
        /// Value to store (slot C).
        rs2: Reg,
    },
    /// `SFENCE.VMA rs1` (spec §8.10).
    SfenceVma {
        /// The address whose page is covered, or `r0` for every address.
        rs1: Reg,
    },
    /// `op.D` / `op.W fd, fs1, fs2` (spec §13.5).
    Real {
        /// The operation.
        op: RealOp,
        /// The format of the result.
        format: Format,
        /// Destination.
        fd: FReg,
        /// First source.
        fs1: FReg,
        /// Second source.
        fs2: FReg,
    },
    /// `FMA fd, fs1, fs2, fs3`: fs1 × fs2 + fs3, cut once.
    Fma {
        /// The format of the result.
        format: Format,
        /// Destination.
        fd: FReg,
        /// First factor.
        fs1: FReg,
        /// Second factor.
        fs2: FReg,
        /// What is added.
        fs3: FReg,
    },
    /// `FSQRT fd, fs1`.
    Fsqrt {
        /// The format of the result.
        format: Format,
        /// Destination.
        fd: FReg,
        /// Source.
        fs1: FReg,
    },
    /// `FCMP rd, fs1, fs2`.
    Fcmp {
        /// Receives −1, 0, 1 or 2.
        rd: Reg,
        /// Left operand.
        fs1: FReg,
        /// Right operand.
        fs2: FReg,
    },
    /// `FTOW rd, fs1`, `FTOW.N` and `FTOW.F`.
    Ftow {
        /// Rounding mode.
        mode: DivMode,
        /// Destination.
        rd: Reg,
        /// Source.
        fs1: FReg,
    },
    /// `WTOF fd, rs1`.
    Wtof {
        /// The format of the result.
        format: Format,
        /// Destination.
        fd: FReg,
        /// Source.
        rs1: Reg,
    },
    /// `FLW` and `FLD fd, imm15(rs1)` (spec §13.6).
    LoadReal {
        /// What is in memory.
        format: Format,
        /// Destination.
        fd: FReg,
        /// Base address.
        rs1: Reg,
        /// Offset.
        imm: Imm15,
    },
    /// `FSW` and `FSD fs2, imm15(rs1)`.
    StoreReal {
        /// What goes to memory.
        format: Format,
        /// Value to store (slot A).
        fs2: FReg,
        /// Base address (slot B).
        rs1: Reg,
        /// Offset.
        imm: Imm15,
    },
    /// `ECALL`.
    Ecall,
    /// `EBREAK`.
    Ebreak,
    /// `SRET`.
    Sret,
    /// `MRET`.
    Mret,
    /// `WFI`.
    Wfi,
}

impl Instruction {
    /// The instruction's opcode.
    #[must_use]
    pub const fn opcode(&self) -> Opcode {
        match *self {
            Self::Reg { op, .. } => op.opcode(),
            Self::Imm { op, .. } => op.opcode(),
            Self::Div { op, .. } => op.opcode(),
            Self::Wrap { .. } => Opcode::Wrap,
            Self::Bmul { .. } => Opcode::Bmul,
            Self::Bmulh { .. } => Opcode::Bmulh,
            Self::Load { op, .. } => op.opcode(),
            Self::Store { op, .. } => op.opcode(),
            Self::Jal { .. } => Opcode::Jal,
            Self::Jalr { .. } => Opcode::Jalr,
            Self::B3 { .. } => Opcode::B3,
            Self::Upper { op, .. } => op.opcode(),
            Self::Csr { op, .. } => op.opcode(),
            Self::LrW { .. } => Opcode::LrW,
            Self::ScW { .. } => Opcode::ScW,
            Self::SfenceVma { .. } => Opcode::SfenceVma,
            Self::Real { op, .. } => op.opcode(),
            Self::Fma { .. } => Opcode::Fma,
            Self::Fsqrt { .. } => Opcode::Fsqrt,
            Self::Fcmp { .. } => Opcode::Fcmp,
            Self::Ftow { .. } => Opcode::Ftow,
            Self::Wtof { .. } => Opcode::Wtof,
            Self::LoadReal { format, .. } => match format {
                Format::F27 => Opcode::Flw,
                Format::F54 => Opcode::Fld,
            },
            Self::StoreReal { format, .. } => match format {
                Format::F27 => Opcode::Fsw,
                Format::F54 => Opcode::Fsd,
            },
            Self::Ecall => Opcode::Ecall,
            Self::Ebreak => Opcode::Ebreak,
            Self::Sret => Opcode::Sret,
            Self::Mret => Opcode::Mret,
            Self::Wfi => Opcode::Wfi,
        }
    }
}

/// Disassembles the instruction in the assembly syntax of the specification,
/// with ABI register names: `ADDI a0, a0, -1`, `LW t0, 3(sp)`, `WRAPU a0, a0, 32`.
impl fmt::Display for Instruction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mn = self.opcode().mnemonic();
        let us = |w: Width| if w.is_signed() { 'S' } else { 'U' };
        match *self {
            Self::Reg { rd, rs1, rs2, .. } => write!(f, "{mn} {rd}, {rs1}, {rs2}"),
            Self::Imm { rd, rs1, imm, .. } | Self::Jalr { rd, rs1, imm } => {
                write!(f, "{mn} {rd}, {rs1}, {imm}")
            }
            Self::Div {
                mode, rd, rs1, rs2, ..
            } => {
                write!(f, "{mn}{} {rd}, {rs1}, {rs2}", mode.suffix())
            }
            Self::Wrap { width, rd, rs1 } => {
                write!(f, "{mn}{} {rd}, {rs1}, {}", us(width), width.bits())
            }
            Self::Bmul {
                width,
                rd,
                rs1,
                rs2,
            } => {
                write!(f, "{mn}{} {rd}, {rs1}, {rs2}, {}", us(width), width.bits())
            }
            Self::Bmulh {
                width,
                rd,
                rs1,
                rs2,
            } => {
                write!(f, "{mn} {rd}, {rs1}, {rs2}, {}", width.bits())
            }
            Self::Load { rd, rs1, imm, .. } => write!(f, "{mn} {rd}, {imm}({rs1})"),
            Self::Store { rs2, rs1, imm, .. } => write!(f, "{mn} {rs2}, {imm}({rs1})"),
            Self::Jal { rd, imm } => write!(f, "{mn} {rd}, {:+}", imm.value()),
            Self::B3 {
                rs1,
                rs2,
                off_n,
                off_z,
                off_p,
            } => write!(
                f,
                "{mn} {rs1}, {rs2}, {:+}, {:+}, {:+}",
                off_n.value(),
                off_z.value(),
                off_p.value()
            ),
            Self::Upper { rd, imm, .. } => write!(f, "{mn} {rd}, {imm}"),
            Self::Csr { rd, csr, rs1, .. } => write!(f, "{mn} {rd}, {csr}, {rs1}"),
            Self::LrW { rd, rs1 } => write!(f, "{mn} {rd}, ({rs1})"),
            Self::ScW { rd, rs1, rs2 } => write!(f, "{mn} {rd}, {rs2}, ({rs1})"),
            Self::SfenceVma { rs1 } => write!(f, "{mn} {rs1}"),
            Self::Real {
                format,
                fd,
                fs1,
                fs2,
                ..
            } => {
                write!(f, "{mn}{} {fd}, {fs1}, {fs2}", format.suffix())
            }
            Self::Fma {
                format,
                fd,
                fs1,
                fs2,
                fs3,
            } => {
                write!(f, "{mn}{} {fd}, {fs1}, {fs2}, {fs3}", format.suffix())
            }
            Self::Fsqrt { format, fd, fs1 } => {
                write!(f, "{mn}{} {fd}, {fs1}", format.suffix())
            }
            Self::Fcmp { rd, fs1, fs2 } => write!(f, "{mn} {rd}, {fs1}, {fs2}"),
            Self::Ftow { mode, rd, fs1 } => write!(f, "{mn}{} {rd}, {fs1}", mode.suffix()),
            Self::Wtof { format, fd, rs1 } => {
                write!(f, "{mn}{} {fd}, {rs1}", format.suffix())
            }
            Self::LoadReal { fd, rs1, imm, .. } => write!(f, "{mn} {fd}, {imm}({rs1})"),
            Self::StoreReal { fs2, rs1, imm, .. } => write!(f, "{mn} {fs2}, {imm}({rs1})"),
            Self::Ecall | Self::Ebreak | Self::Sret | Self::Mret | Self::Wfi => f.write_str(mn),
        }
    }
}
