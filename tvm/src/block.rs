//! Basic blocks: runs of decoded instructions that the hart executes
//! without going back to its fetch, decode and interrupt checks (ADR-0056).
//!
//! A block holds only what can be executed with registers and RAM. An
//! instruction that needs more ends it: a CSR access, `ECALL`, `WFI`,
//! `SFENCE.VMA`, `LR.W`, a word that does not decode. So does, while it
//! runs, an instruction that would trap or use a device. The hart then
//! executes that one with [`Hart::step`](crate::hart::Hart::step), which
//! stays the only full definition of an instruction here.
//!
//! Blocks are kept by physical address. [`Ram`] counts the changes of each
//! [`GRANULE`] of memory that holds code, and a block lies in one granule,
//! so one comparison tells whether a block still matches memory, whoever
//! wrote it: the hart, the disk or the blitter. TISA has no instruction
//! that announces new code: a store is seen by the next fetch (spec §3.4).

use tisa::instruction::{DivMode, DivOp, ImmOp, LoadOp, RegOp, StoreOp, UpperOp};
use tisa::{Instruction, Reg, Word};

use crate::bus::{Bus, CodeVersion, GRANULE, Ram};

/// What an [`Op`] does. Operations on registers come in two forms, with a
/// register (`R`) or an immediate (`I`) as the second operand. The most
/// frequent instructions have a kind of their own, so that the hart finds
/// what to do with one jump.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)] // a tag of its own, which the hart's jump uses as it is
pub enum Kind {
    /// `I(RegOp::Add)`: 30% of the instructions of a shell session.
    Addi,
    /// `R(RegOp::Add)`.
    Add,
    /// `R(RegOp::Sub)`.
    Sub,
    /// `R(RegOp::Mul)`.
    Mul,
    /// `I(RegOp::Cmp)`.
    Cmpi,
    /// `I(RegOp::Bsh)`.
    Bshi,
    /// `Load(LoadOp::Lw)`.
    Lw,
    /// `Load(LoadOp::Lt)`.
    Lt,
    /// `Store(StoreOp::Sw)`.
    Sw,
    /// `Store(StoreOp::St)`.
    St,
    /// `op rd, a, b`.
    R(RegOp),
    /// `op rd, a, imm`: `ImmOp`s are written as the `RegOp` they share.
    I(RegOp),
    /// `DIV` and `REM`, with their rounding mode.
    Div(DivOp, DivMode),
    /// `WRAPU` and `WRAPS`, with the width code in `imm`.
    Wrap,
    /// `BMULU` and `BMULS`, with the width code in `imm`.
    Bmul,
    /// `BMULH`, with the width code in `imm`.
    Bmulh,
    /// `op rd, imm(a)`.
    Load(LoadOp),
    /// `op b, imm(a)`.
    Store(StoreOp),
    /// `LUI` and `AUIPC`.
    Upper(UpperOp),
    /// `JAL`, with the offset in trytes in `imm`.
    Jal,
    /// `JALR`.
    Jalr,
    /// An instruction of extension "F": number `imm` of the `reals` of the block.
    Real,
    /// `B3`, with its three offsets, in instructions, in the octets of `imm`.
    B3,
}

impl Kind {
    /// The kind of its own of a frequent instruction; any other unchanged.
    const fn frequent(self) -> Self {
        match self {
            Self::I(RegOp::Add) => Self::Addi,
            Self::R(RegOp::Add) => Self::Add,
            Self::R(RegOp::Sub) => Self::Sub,
            Self::R(RegOp::Mul) => Self::Mul,
            Self::I(RegOp::Cmp) => Self::Cmpi,
            Self::I(RegOp::Bsh) => Self::Bshi,
            Self::Load(LoadOp::Lw) => Self::Lw,
            Self::Load(LoadOp::Lt) => Self::Lt,
            Self::Store(StoreOp::Sw) => Self::Sw,
            Self::Store(StoreOp::St) => Self::St,
            other => other,
        }
    }
}

/// A decoded instruction, ready to run: registers are indices of
/// [`Registers`](crate::hart::Registers), and a destination `r0` is the
/// index that nothing reads.
#[derive(Clone, Copy, Debug)]
pub struct Op {
    /// What it does.
    pub kind: Kind,
    /// The destination.
    pub rd: u8,
    /// The first source.
    pub a: u8,
    /// The second source, or the source of a store.
    pub b: u8,
    /// The immediate, as `kind` says.
    pub imm: i32,
}

/// The index of registers where results for `r0` go.
pub const DISCARD: u8 = 31;

/// The offsets of a [`Kind::B3`] for less, equal and greater.
#[must_use]
#[inline]
pub const fn offsets(imm: i32) -> [i8; 3] {
    let [n, z, p, _] = imm.to_le_bytes();
    [n as i8, z as i8, p as i8]
}

impl Op {
    /// The form of `inst` that a block holds, or `None` if only
    /// [`Hart::step`](crate::hart::Hart::step) can execute it.
    #[allow(clippy::too_many_lines)] // one arm for each form of instruction
    fn new(inst: Instruction) -> Option<Self> {
        let dest = |r: Reg| {
            if r == Reg::ZERO {
                DISCARD
            } else {
                r.index() as u8
            }
        };
        let src = |r: Reg| r.index() as u8;
        let zero = src(Reg::ZERO);
        let op = |kind: Kind, rd, a, b, imm| {
            Some(Self {
                kind: kind.frequent(),
                rd,
                a,
                b,
                imm,
            })
        };
        match inst {
            Instruction::Reg {
                op: o,
                rd,
                rs1,
                rs2,
            } => op(Kind::R(o), dest(rd), src(rs1), src(rs2), 0),
            Instruction::Imm {
                op: o,
                rd,
                rs1,
                imm,
            } => op(
                Kind::I(ImmOp::reg_op(o)),
                dest(rd),
                src(rs1),
                zero,
                imm.value(),
            ),
            Instruction::Div {
                op: o,
                mode,
                rd,
                rs1,
                rs2,
            } => op(Kind::Div(o, mode), dest(rd), src(rs1), src(rs2), 0),
            Instruction::Wrap { width, rd, rs1 } => {
                op(Kind::Wrap, dest(rd), src(rs1), zero, width.code() as i32)
            }
            Instruction::Bmul {
                width,
                rd,
                rs1,
                rs2,
            } => op(
                Kind::Bmul,
                dest(rd),
                src(rs1),
                src(rs2),
                width.code() as i32,
            ),
            Instruction::Bmulh {
                width,
                rd,
                rs1,
                rs2,
            } => op(
                Kind::Bmulh,
                dest(rd),
                src(rs1),
                src(rs2),
                width.code() as i32,
            ),
            Instruction::Load {
                op: o,
                rd,
                rs1,
                imm,
            } => op(Kind::Load(o), dest(rd), src(rs1), zero, imm.value()),
            Instruction::Store {
                op: o,
                rs2,
                rs1,
                imm,
            } => op(Kind::Store(o), DISCARD, src(rs1), src(rs2), imm.value()),
            Instruction::Upper { op: o, rd, imm } => {
                op(Kind::Upper(o), dest(rd), zero, zero, imm.value())
            }
            Instruction::Jal { rd, imm } => op(Kind::Jal, dest(rd), zero, zero, 3 * imm.value()),
            Instruction::Jalr { rd, rs1, imm } => {
                op(Kind::Jalr, dest(rd), src(rs1), zero, imm.value())
            }
            Instruction::B3 {
                rs1,
                rs2,
                off_n,
                off_z,
                off_p,
            } => {
                // A 5-trit offset is in −121 … 121, so it fits an octet.
                let octet = |v: i32| v as u8;
                let imm = i32::from_le_bytes([
                    octet(off_n.value()),
                    octet(off_z.value()),
                    octet(off_p.value()),
                    0,
                ]);
                op(Kind::B3, DISCARD, src(rs1), src(rs2), imm)
            }
            Instruction::LrW { .. }
            | Instruction::ScW { .. }
            | Instruction::Csr { .. }
            | Instruction::Real { .. }
            | Instruction::Fma { .. }
            | Instruction::Fsqrt { .. }
            | Instruction::Fcmp { .. }
            | Instruction::Ftow { .. }
            | Instruction::Wtof { .. }
            | Instruction::LoadReal { .. }
            | Instruction::StoreReal { .. }
            | Instruction::Ecall
            | Instruction::Ebreak
            | Instruction::Mret
            | Instruction::Sret
            | Instruction::Wfi
            | Instruction::SfenceVma { .. } => None,
        }
    }

    /// The form of `inst` in a block whose `reals` are so far these. One of extension
    /// "F" goes there whole: its arithmetic costs far more than finding it.
    fn in_block(inst: Instruction, reals: &mut Vec<Instruction>) -> Option<Self> {
        if !inst.opcode().is_extension_f() {
            return Self::new(inst);
        }
        reals.push(inst);
        Some(Self {
            kind: Kind::Real,
            rd: DISCARD,
            a: DISCARD,
            b: DISCARD,
            imm: reals.len() as i32 - 1,
        })
    }

    /// Whether the instruction sets `pc`, and so ends a block.
    const fn jumps(&self) -> bool {
        matches!(self.kind, Kind::Jal | Kind::Jalr | Kind::B3)
    }
}

/// The instructions from one physical address on.
#[derive(Clone, Debug)]
pub struct Block {
    start: Word,
    granule: usize,
    version: CodeVersion,
    /// Empty if the first instruction cannot be in a block.
    pub ops: Vec<Op>,
    /// The instructions of extension "F" among them.
    pub reals: Vec<Instruction>,
}

/// The blocks a hart has decoded: a direct-mapped table by physical
/// address. It changes only how fast a hart runs, so two tables always
/// compare equal.
#[derive(Clone, Default)]
pub struct Blocks(Vec<Block>);

/// The number of entries of [`Blocks`].
const BLOCKS: usize = 16_384;

impl Blocks {
    /// The block that starts at physical address `start`, decoded again if
    /// memory changed since it was kept; `None` if there is no RAM there.
    #[inline]
    pub fn get(&mut self, bus: &mut impl Bus, start: Word) -> Option<&Block> {
        let ram = bus.ram_mut();
        if self.0.is_empty() {
            self.fill();
        }
        // Blocks start at multiples of 3, which shares no factor with the
        // size of the table: neighbors go to different entries.
        let slot = &mut self.0[start.value() as usize % BLOCKS];
        if slot.start != start || ram.code_version(slot.granule) != Some(slot.version) {
            build(slot, ram, start, ram.granule(start)?);
        }
        Some(slot)
    }

    /// Allocates the table, when the first block is wanted.
    #[cold]
    fn fill(&mut self) {
        let none = Block {
            start: Word::ZERO,
            granule: 0,
            version: CodeVersion::NONE,
            ops: Vec::new(),
            reals: Vec::new(),
        };
        self.0 = vec![none; BLOCKS];
    }
}

/// Decodes the block at `start` into `slot`.
#[cold]
fn build(slot: &mut Block, ram: &mut Ram, start: Word, granule: usize) {
    slot.start = start;
    slot.granule = granule;
    slot.version = ram.watch_code(granule);
    slot.ops.clear();
    slot.reals.clear();
    let left = GRANULE - (start.value() - ram.base().value()).rem_euclid(GRANULE);
    for i in 0..left / 3 {
        let op = ram
            .read_trytes(start.wrapping_add(3 * i))
            .ok()
            .and_then(|word| Instruction::decode(word).ok())
            .and_then(|inst| Op::in_block(inst, &mut slot.reals));
        let Some(op) = op else { break };
        slot.ops.push(op);
        if op.jumps() {
            break;
        }
    }
}

impl PartialEq for Blocks {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Blocks {}

impl core::fmt::Debug for Blocks {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Blocks")
    }
}
