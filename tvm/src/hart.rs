//! A hart: one TISA processor's architectural state and its execution cycle.
//!
//! [`Hart::step`] runs one instruction as *fetch → decode → execute*. The
//! value computations come from [`tisa::semantics`]; this module only moves
//! values between registers, memory and `pc`. Every exception is detected
//! before the first write, so a trapping instruction has no effect.

use core::fmt;

use tisa::instruction::{DivOp, UpperOp};
use tisa::semantics;
use tisa::ternary::pow3;
use tisa::{Instruction, Reg, Word};

use crate::access;
use crate::bus::{Bus, Unbacked};
use crate::trap::{Cause, Trap};

/// The 27 general-purpose registers (spec §2.1). Writes to `r0` are discarded.
#[derive(Clone, PartialEq, Eq)]
pub struct Registers([Word; Reg::COUNT]);

impl Registers {
    /// All registers zero.
    #[must_use]
    pub const fn new() -> Self {
        Self([Word::ZERO; Reg::COUNT])
    }

    /// Reads register `r`.
    #[must_use]
    pub const fn get(&self, r: Reg) -> Word {
        self.0[r.index()]
    }

    /// Writes register `r`; a write to `r0` is discarded.
    pub const fn set(&mut self, r: Reg, value: Word) {
        if r.field() != 0 {
            self.0[r.index()] = value;
        }
    }
}

impl Default for Registers {
    fn default() -> Self {
        Self::new()
    }
}

/// Lists the non-zero registers by ABI name.
impl fmt::Debug for Registers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map()
            .entries(
                Reg::all()
                    .filter(|&r| self.get(r) != Word::ZERO)
                    .map(|r| (r.abi_name(), self.get(r))),
            )
            .finish()
    }
}

/// One hardware thread: registers and program counter (spec chapter 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hart {
    /// The general-purpose registers.
    pub regs: Registers,
    pc: Word,
}

impl Hart {
    /// A hart with all registers zero, about to execute at `pc`.
    ///
    /// # Panics
    ///
    /// Panics if `pc` is not a multiple of 3: spec §2.2 makes that state unreachable.
    #[must_use]
    pub fn new(pc: Word) -> Self {
        assert!(pc.is_aligned(), "pc must be a multiple of 3");
        Self {
            regs: Registers::new(),
            pc,
        }
    }

    /// The program counter.
    #[must_use]
    pub const fn pc(&self) -> Word {
        self.pc
    }

    /// Moves `pc` to the next instruction, as after an `ECALL` that the
    /// environment has serviced (spec §9.4).
    pub fn skip(&mut self) {
        self.pc = self.pc.wrapping_add(3);
    }

    /// Fetches and decodes the instruction at `pc` without executing it.
    ///
    /// # Errors
    ///
    /// Returns the *instruction-access-fault* or *illegal-instruction* trap
    /// that executing it would raise.
    pub fn fetch(&self, bus: &impl Bus) -> Result<(Word, Instruction), Trap> {
        let pc = self.pc;
        let word = access::fetch(bus, pc).map_err(|Unbacked(addr)| Trap {
            cause: Cause::InstructionAccessFault { addr },
            pc,
            word: None,
        })?;
        let inst = Instruction::decode(word).map_err(|e| Trap {
            cause: Cause::IllegalInstruction(e),
            pc,
            word: Some(word),
        })?;
        Ok((word, inst))
    }

    /// Executes one instruction.
    ///
    /// # Errors
    ///
    /// Returns the exception the instruction raised. The hart and the bus are
    /// then unchanged; in particular `pc` still addresses the instruction.
    pub fn step(&mut self, bus: &mut impl Bus) -> Result<(), Trap> {
        let (word, inst) = self.fetch(bus)?;
        self.execute(bus, inst).map_err(|cause| Trap {
            cause,
            pc: self.pc,
            word: Some(word),
        })
    }

    /// Executes a decoded instruction at the current `pc`.
    ///
    /// # Errors
    ///
    /// Returns the exception the instruction raised, having changed nothing.
    pub fn execute(&mut self, bus: &mut impl Bus, inst: Instruction) -> Result<(), Cause> {
        let x = |r: Reg| self.regs.get(r);
        let next = self.pc.wrapping_add(3);
        let (rd, value) = match inst {
            Instruction::Reg { op, rd, rs1, rs2 } => (rd, semantics::alu(op, x(rs1), x(rs2))),
            Instruction::Imm { op, rd, rs1, imm } => {
                (rd, semantics::alu(op.reg_op(), x(rs1), imm.into()))
            }
            Instruction::Div {
                op,
                mode,
                rd,
                rs1,
                rs2,
            } => {
                let (q, r) =
                    semantics::divide(mode, x(rs1), x(rs2)).ok_or(Cause::IntegerDivideByZero)?;
                (rd, if op == DivOp::Div { q } else { r })
            }
            Instruction::Wrap { width, rd, rs1 } => (rd, semantics::wrap_to(x(rs1), width)),
            Instruction::Bmul {
                width,
                rd,
                rs1,
                rs2,
            } => (rd, semantics::binary_mul(x(rs1), x(rs2), width)),
            Instruction::Bmulh {
                width,
                rd,
                rs1,
                rs2,
            } => (rd, semantics::binary_mul_high(x(rs1), x(rs2), width)),
            Instruction::Load { op, rd, rs1, imm } => {
                let ea = x(rs1).wrapping_add(imm.into());
                (rd, access::load(bus, op.access(), ea)?)
            }
            Instruction::Store { op, rs2, rs1, imm } => {
                let ea = x(rs1).wrapping_add(imm.into());
                access::store(bus, op.access(), ea, x(rs2))?;
                (Reg::ZERO, Word::ZERO)
            }
            Instruction::Upper { op, rd, imm } => {
                let offset = i128::from(imm.value()) * pow3(9);
                let value = match op {
                    UpperOp::Lui => Word::new(offset).expect("imm18 × 3⁹ fits a word"),
                    UpperOp::Auipc => Word::wrapping(i128::from(self.pc) + offset),
                };
                (rd, value)
            }
            Instruction::Jal { rd, imm } => {
                self.regs.set(rd, next);
                self.pc = self.pc.wrapping_add(3 * i64::from(imm));
                return Ok(());
            }
            Instruction::Jalr { rd, rs1, imm } => {
                let target = x(rs1).wrapping_add(imm.into());
                if !target.is_aligned() {
                    return Err(Cause::InstructionAddressMisaligned { target });
                }
                // x[rs1] was read above, so rd may equal rs1.
                self.regs.set(rd, next);
                self.pc = target;
                return Ok(());
            }
            Instruction::B3 {
                rs1,
                rs2,
                off_n,
                off_z,
                off_p,
            } => {
                let off = match x(rs1).cmp(&x(rs2)) {
                    core::cmp::Ordering::Less => off_n,
                    core::cmp::Ordering::Equal => off_z,
                    core::cmp::Ordering::Greater => off_p,
                };
                self.pc = self.pc.wrapping_add(3 * i64::from(off));
                return Ok(());
            }
            Instruction::Ecall => return Err(Cause::EnvironmentCall),
            Instruction::Ebreak => return Err(Cause::Breakpoint),
        };
        self.regs.set(rd, value);
        self.pc = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::Ram;
    use tisa::instruction::{Imm15, Offset, RegOp};

    const BASE: i64 = 19683;

    fn w(v: i64) -> Word {
        Word::new(v.into()).unwrap()
    }

    fn setup(program: &[Instruction]) -> (Hart, Ram) {
        let mut ram = Ram::new(w(BASE), 3 * 64);
        let trytes: Vec<_> = program
            .iter()
            .flat_map(|i| i.encode().to_trytes())
            .collect();
        access::write_all(&mut ram, w(BASE), &trytes).unwrap();
        (Hart::new(w(BASE)), ram)
    }

    #[test]
    fn r0_ignores_writes_but_effects_happen() {
        let add = Instruction::Imm {
            op: tisa::instruction::ImmOp::Addi,
            rd: Reg::ZERO,
            rs1: Reg::ZERO,
            imm: Imm15::new(5).unwrap(),
        };
        let (mut hart, mut ram) = setup(&[add]);
        hart.step(&mut ram).unwrap();
        assert_eq!(hart.regs.get(Reg::ZERO), Word::ZERO);
        assert_eq!(hart.pc(), w(BASE + 3));
    }

    #[test]
    fn trapping_instruction_changes_nothing() {
        let div = Instruction::Div {
            op: DivOp::Div,
            mode: tisa::instruction::DivMode::Truncate,
            rd: Reg::A0,
            rs1: Reg::A1,
            rs2: Reg::ZERO,
        };
        let (mut hart, mut ram) = setup(&[div]);
        hart.regs.set(Reg::A0, w(7));
        let before = hart.clone();
        let trap = hart.step(&mut ram).unwrap_err();
        assert_eq!(trap.cause, Cause::IntegerDivideByZero);
        assert_eq!(trap.pc, w(BASE));
        assert_eq!(hart, before);
    }

    #[test]
    fn zeroed_memory_is_illegal() {
        let (mut hart, mut ram) = setup(&[]);
        let trap = hart.step(&mut ram).unwrap_err();
        assert_eq!(
            trap.cause,
            Cause::IllegalInstruction(tisa::DecodeError::UnassignedOpcode(0))
        );
    }

    #[test]
    fn fetch_fault_reports_the_address() {
        let mut ram = Ram::new(w(BASE), 3);
        let mut hart = Hart::new(w(BASE + 3));
        let trap = hart.step(&mut ram).unwrap_err();
        assert_eq!(
            trap.cause,
            Cause::InstructionAccessFault { addr: w(BASE + 3) }
        );
        assert_eq!(trap.word, None);
    }

    #[test]
    fn b3_takes_the_offset_of_the_comparison() {
        let off = |v| Offset::new(v).unwrap();
        let b3 = Instruction::B3 {
            rs1: Reg::A0,
            rs2: Reg::A1,
            off_n: off(-2),
            off_z: off(0),
            off_p: off(5),
        };
        for (a, b, target) in [(1, 2, BASE - 6), (2, 2, BASE), (3, 2, BASE + 15)] {
            let (mut hart, mut ram) = setup(&[b3]);
            hart.regs.set(Reg::A0, w(a));
            hart.regs.set(Reg::A1, w(b));
            hart.step(&mut ram).unwrap();
            assert_eq!(hart.pc(), w(target));
        }
    }

    #[test]
    fn jalr_reads_rs1_before_writing_rd() {
        let jalr = Instruction::Jalr {
            rd: Reg::RA,
            rs1: Reg::RA,
            imm: Imm15::new(3).unwrap(),
        };
        let (mut hart, mut ram) = setup(&[jalr]);
        hart.regs.set(Reg::RA, w(BASE + 30));
        hart.step(&mut ram).unwrap();
        assert_eq!(hart.pc(), w(BASE + 33));
        assert_eq!(hart.regs.get(Reg::RA), w(BASE + 3));
        // A misaligned target traps and leaves ra alone.
        let (mut hart, mut ram) = setup(&[Instruction::Jalr {
            rd: Reg::RA,
            rs1: Reg::A0,
            imm: Imm15::new(1).unwrap(),
        }]);
        let trap = hart.step(&mut ram).unwrap_err();
        assert_eq!(
            trap.cause,
            Cause::InstructionAddressMisaligned { target: w(1) }
        );
        assert_eq!(hart.regs.get(Reg::RA), Word::ZERO);
    }

    #[test]
    fn reg_ops_use_semantics() {
        let cmp = Instruction::Reg {
            op: RegOp::Cmp,
            rd: Reg::T0,
            rs1: Reg::A0,
            rs2: Reg::ZERO,
        };
        let (mut hart, mut ram) = setup(&[cmp]);
        hart.regs.set(Reg::A0, w(-42));
        hart.step(&mut ram).unwrap();
        assert_eq!(hart.regs.get(Reg::T0), w(-1));
    }
}
