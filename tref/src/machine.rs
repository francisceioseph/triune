//! A reference hart: registers, `pc` and memory held as trits, and one
//! instruction executed per [`Machine::step`] (spec chapters 2, 3, 5
//! and 13, and the atomic accesses of §8.11).
//!
//! It shares only the decoder with TVM: [`Instruction::decode`] is checked
//! separately, word by word, against the encoding tables of chapter 4.
//! Everything after decoding, from effective addresses to the faults and
//! their order, is computed here again on trits.

use core::fmt;

use tisa::instruction::{CsrOp, DivOp, LoadOp, RealOp, StoreOp, UpperOp};
use tisa::privileged::Csr;
use tisa::real::{F54, Format};
use tisa::ternary::Trit;
use tisa::{FReg, Instruction, Reg, Tryte, Word};

use crate::alu::{self, WORD};
use crate::real::{self, Real};
use crate::trits::Trits;

/// The number of trits in a tryte.
const TRYTE: usize = 9;

/// An exception of spec §5.10, or an instruction this model does not cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exception {
    /// *illegal-instruction*.
    IllegalInstruction,
    /// *instruction-address-misaligned*.
    InstructionAddressMisaligned,
    /// *load-address-misaligned*.
    LoadAddressMisaligned,
    /// *store-address-misaligned*.
    StoreAddressMisaligned,
    /// *instruction-access-fault*.
    InstructionAccessFault,
    /// *load-access-fault*.
    LoadAccessFault,
    /// *store-access-fault*.
    StoreAccessFault,
    /// *integer-divide-by-zero*.
    IntegerDivideByZero,
    /// *environment-call*.
    EnvironmentCall,
    /// *breakpoint*.
    Breakpoint,
    /// Not an exception of the architecture: an instruction of extension
    /// "B", or a privileged instruction of chapters 7 and 8, which the model
    /// does not cover. The machine is unchanged.
    NotModelled(Instruction),
}

impl Exception {
    /// The exception's name as written in the specification.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::IllegalInstruction => "illegal-instruction",
            Self::InstructionAddressMisaligned => "instruction-address-misaligned",
            Self::LoadAddressMisaligned => "load-address-misaligned",
            Self::StoreAddressMisaligned => "store-address-misaligned",
            Self::InstructionAccessFault => "instruction-access-fault",
            Self::LoadAccessFault => "load-access-fault",
            Self::StoreAccessFault => "store-access-fault",
            Self::IntegerDivideByZero => "integer-divide-by-zero",
            Self::EnvironmentCall => "environment-call",
            Self::Breakpoint => "breakpoint",
            Self::NotModelled(_) => "not-modelled",
        }
    }
}

impl fmt::Display for Exception {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotModelled(inst) => write!(f, "not modelled: {inst}"),
            _ => f.write_str(self.name()),
        }
    }
}

/// A hart and its memory: one contiguous block of trytes from `base`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    regs: Vec<Trits>,
    pc: Trits,
    base: Trits,
    memory: Vec<Trits>,
    /// The registers of real numbers, 54 trits each (spec §13.4).
    reals: Vec<Trits>,
    /// `FS` of `mstatus` (spec §13.7), the only field of a CSR in the model.
    fs: Trit,
    /// The memory index of the word `LR.W` reserved (spec §8.11). The model
    /// has no translation, so an index stands for a physical address.
    reservation: Option<usize>,
}

/// The value of an immediate field, as trits.
fn imm(v: impl Into<i64>) -> Trits {
    Trits::from_word(Word::new(v.into().into()).expect("an immediate fits a word"))
}

/// Whether an address is a multiple of 3: its trit t0 is `0` (spec §3.3).
fn is_aligned(addr: &Trits) -> bool {
    addr.trit(0) == Trit::Zero
}

/// wrap27(a + b): every address and `pc` computation.
fn add27(a: &Trits, b: &Trits) -> Trits {
    a.add(b).low(WORD)
}

impl Machine {
    /// A machine with `size` zero trytes of memory from `base`, all registers
    /// zero, about to execute at `pc`.
    #[must_use]
    pub fn new(base: Word, size: usize, pc: Word) -> Self {
        Self {
            regs: vec![Trits::ZERO; Reg::COUNT],
            pc: Trits::from_word(pc),
            base: Trits::from_word(base),
            memory: vec![Trits::ZERO; size],
            reals: vec![Trits::ZERO; FReg::COUNT],
            fs: Trit::Zero,
            reservation: None,
        }
    }

    /// Register `r` of real numbers.
    #[must_use]
    pub fn real(&self, r: FReg) -> F54 {
        real::register(&self.reals[r.index()])
    }

    /// Sets register `r` of real numbers; a write to `f0` is discarded.
    pub fn set_real(&mut self, r: FReg, v: F54) {
        if r != FReg::ZERO {
            self.reals[r.index()] = real::trits(v);
        }
    }

    /// `FS` of `mstatus`.
    #[must_use]
    pub const fn fs(&self) -> Trit {
        self.fs
    }

    /// Sets `FS` of `mstatus`.
    pub const fn set_fs(&mut self, fs: Trit) {
        self.fs = fs;
    }

    /// Register `r`.
    #[must_use]
    pub fn reg(&self, r: Reg) -> Word {
        self.regs[r.index()]
            .to_word()
            .expect("registers hold words")
    }

    /// Sets register `r`; a write to `r0` is discarded (spec §2.1).
    pub fn set_reg(&mut self, r: Reg, v: Word) {
        self.write_reg(r, Trits::from_word(v));
    }

    fn write_reg(&mut self, r: Reg, v: Trits) {
        debug_assert!(v.width() <= WORD);
        if r != Reg::ZERO {
            self.regs[r.index()] = v;
        }
    }

    /// The program counter.
    #[must_use]
    pub fn pc(&self) -> Word {
        self.pc.to_word().expect("pc holds a word")
    }

    /// The memory, from `base` up.
    pub fn memory(&self) -> impl Iterator<Item = Tryte> + '_ {
        self.memory
            .iter()
            .map(|t| t.to_tryte().expect("memory holds trytes"))
    }

    /// The index of `addr` in memory, if memory backs it.
    fn index(&self, addr: &Trits) -> Option<usize> {
        // The offset from the base is exact; only then does it become an index.
        let offset = addr.sub(&self.base).to_i128();
        usize::try_from(offset)
            .ok()
            .filter(|&i| i < self.memory.len())
    }

    /// Reads the tryte at `addr`, if memory backs it.
    #[must_use]
    pub fn read(&self, addr: Word) -> Option<Tryte> {
        let i = self.index(&Trits::from_word(addr))?;
        self.memory[i].to_tryte()
    }

    /// Writes the tryte at `addr`; returns `false` if memory does not back it.
    pub fn write(&mut self, addr: Word, t: Tryte) -> bool {
        match self.index(&Trits::from_word(addr)) {
            Some(i) => {
                self.memory[i] = Trits::from_tryte(t);
                true
            }
            None => false,
        }
    }

    /// The memory indices of the `n` trytes from `addr`, wrapping around the
    /// address space, or `None` if any of them is unbacked.
    fn indices(&self, addr: &Trits, n: usize) -> Option<Vec<usize>> {
        let mut a = addr.clone();
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(self.index(&a)?);
            a = add27(&a, &Trits::one());
        }
        Some(out)
    }

    /// The word whose trytes, least significant first, are at `indices`:
    /// their trits side by side (spec §3.2).
    fn word_at(&self, indices: &[usize]) -> Trits {
        indices
            .iter()
            .rev()
            .fold(Trits::ZERO, |acc, &i| self.memory[i].concat(TRYTE, &acc))
    }

    /// Fetches and decodes the instruction at `pc`.
    fn fetch(&self) -> Result<Instruction, Exception> {
        let indices = self
            .indices(&self.pc, 3)
            .ok_or(Exception::InstructionAccessFault)?;
        let word = self.word_at(&indices).to_word().expect("three trytes");
        Instruction::decode(word).map_err(|_| Exception::IllegalInstruction)
    }

    /// The value a load reads at effective address `ea` (spec §5.7).
    fn load(&self, op: LoadOp, ea: &Trits) -> Result<Trits, Exception> {
        let count = match op {
            LoadOp::Lt => 1,
            LoadOp::Lw if is_aligned(ea) => 3,
            LoadOp::Lw => return Err(Exception::LoadAddressMisaligned),
            _ => unreachable!("extension \"B\" is rejected before execution"),
        };
        let at = self.indices(ea, count).ok_or(Exception::LoadAccessFault)?;
        Ok(self.word_at(&at))
    }

    /// Writes `v` at effective address `ea` as a store does (spec §5.7):
    /// every check first, then every tryte.
    fn store(&mut self, op: StoreOp, ea: &Trits, v: &Trits) -> Result<(), Exception> {
        let count = match op {
            StoreOp::St => 1,
            StoreOp::Sw if is_aligned(ea) => 3,
            StoreOp::Sw => return Err(Exception::StoreAddressMisaligned),
            _ => unreachable!("extension \"B\" is rejected before execution"),
        };
        let at = self.indices(ea, count).ok_or(Exception::StoreAccessFault)?;
        self.write_trytes(&at, v);
        Ok(())
    }

    /// Writes the trytes of `v` at `indices`, least significant first, and
    /// ends the reservation if one of them belongs to the reserved word.
    fn write_trytes(&mut self, indices: &[usize], v: &Trits) {
        if let Some(r) = self.reservation
            && indices.iter().any(|i| (r..r + 3).contains(i))
        {
            self.reservation = None;
        }
        // Tryte k holds trits 9k … 9k + 8; for ST that is wrap₉ of the value.
        for (k, &i) in indices.iter().enumerate() {
            self.memory[i] = v.high(TRYTE * k).low(TRYTE);
        }
    }

    /// `LR.W` (spec §8.11): a word load that reserves the word.
    fn load_reserved(&mut self, a: &Trits) -> Result<Trits, Exception> {
        if !is_aligned(a) {
            return Err(Exception::LoadAddressMisaligned);
        }
        let at = self.indices(a, 3).ok_or(Exception::LoadAccessFault)?;
        self.reservation = Some(at[0]);
        Ok(self.word_at(&at))
    }

    /// `SC.W` (spec §8.11): checked as a word store, written only if the word
    /// is reserved. Returns 0 if it stored and 1 if not.
    fn store_conditional(&mut self, a: &Trits, v: &Trits) -> Result<Trits, Exception> {
        if !is_aligned(a) {
            return Err(Exception::StoreAddressMisaligned);
        }
        let at = self.indices(a, 3).ok_or(Exception::StoreAccessFault)?;
        let held = self.reservation.take() == Some(at[0]);
        if held {
            self.write_trytes(&at, v);
        }
        Ok(if held { Trits::ZERO } else { Trits::one() })
    }

    /// The memory indices of the word or the doubleword at `ea`.
    fn real_at(
        &self,
        format: Format,
        ea: &Trits,
        [misaligned, unbacked]: [Exception; 2],
    ) -> Result<Vec<usize>, Exception> {
        let count = match format {
            Format::F27 => 3,
            Format::F54 => 6,
        };
        if !is_aligned(ea) {
            return Err(misaligned);
        }
        self.indices(ea, count).ok_or(unbacked)
    }

    /// An instruction of extension "F" (spec chapter 13).
    fn execute_real(&mut self, inst: Instruction) -> Result<(), Exception> {
        if self.fs == Trit::Zero {
            return Err(Exception::IllegalInstruction);
        }
        let x = |r: FReg| Real::decode(&self.reals[r.index()], Format::F54);
        let (fd, value) = match inst {
            Instruction::Real {
                op,
                format,
                fd,
                fs1,
                fs2,
            } => {
                let (a, b) = (x(fs1), x(fs2));
                let v = match op {
                    RealOp::Fadd => a.add(&b),
                    RealOp::Fsub => a.add(&b.neg()),
                    RealOp::Fmul => a.mul(&b),
                    RealOp::Fdiv => a.div(&b, format),
                };
                (fd, v.widened(format))
            }
            Instruction::Fma {
                format,
                fd,
                fs1,
                fs2,
                fs3,
            } => (fd, x(fs1).mul(&x(fs2)).add(&x(fs3)).widened(format)),
            Instruction::Fsqrt { format, fd, fs1 } => (fd, x(fs1).sqrt(format).widened(format)),
            Instruction::Wtof { format, fd, rs1 } => {
                let v = self.regs[rs1.index()].clone();
                (fd, Real::Finite(v, 0).widened(format))
            }
            Instruction::Fcmp { rd, fs1, fs2 } => {
                let v = match x(fs1).compare(&x(fs2)) {
                    Some(t) => Trits::new(vec![t]),
                    None => Trits::new(vec![Trit::Neg, Trit::Pos]),
                };
                self.write_reg(rd, v);
                return Ok(());
            }
            Instruction::Ftow { mode, rd, fs1 } => {
                let v = Trits::from_word(x(fs1).to_integer(mode));
                self.write_reg(rd, v);
                return Ok(());
            }
            Instruction::LoadReal {
                format,
                fd,
                rs1,
                imm: i,
            } => {
                let ea = add27(&self.regs[rs1.index()], &imm(i));
                let faults = [Exception::LoadAddressMisaligned, Exception::LoadAccessFault];
                let v = self.word_at(&self.real_at(format, &ea, faults)?);
                let v = match format {
                    Format::F27 => Real::decode(&v, format).encode(Format::F54),
                    Format::F54 => v,
                };
                (fd, v)
            }
            Instruction::StoreReal {
                format,
                fs2,
                rs1,
                imm: i,
            } => {
                let ea = add27(&self.regs[rs1.index()], &imm(i));
                let faults = [
                    Exception::StoreAddressMisaligned,
                    Exception::StoreAccessFault,
                ];
                let at = self.real_at(format, &ea, faults)?;
                let v = match format {
                    Format::F27 => x(fs2).encode(format),
                    Format::F54 => self.reals[fs2.index()].clone(),
                };
                self.write_trytes(&at, &v);
                return Ok(());
            }
            _ => unreachable!("only extension \"F\" has real numbers"),
        };
        if fd != FReg::ZERO {
            self.reals[fd.index()] = value;
            self.fs = Trit::Pos;
        }
        Ok(())
    }

    /// `CSRRW`, `CSRRS` and `CSRRC` on `mstatus`, of which the model has `FS`.
    fn execute_status(&mut self, op: CsrOp, rd: Reg, rs1: Reg) {
        let place = tisa::privileged::status::FS as usize;
        let given = self.regs[rs1.index()].trit(place);
        let old = Trits::new(vec![self.fs]).shl(place);
        self.fs = match (op, given) {
            (CsrOp::Csrrw, t) => t,
            (_, Trit::Zero) => self.fs,
            (CsrOp::Csrrs, t) => t,
            (CsrOp::Csrrc, _) => Trit::Zero,
        };
        self.write_reg(rd, old);
    }

    /// Executes one instruction.
    ///
    /// # Errors
    ///
    /// Returns the exception the instruction raised. The machine is then
    /// unchanged, as spec §5.10 requires.
    #[expect(
        clippy::too_many_lines,
        reason = "a flat dispatch over the instructions"
    )]
    pub fn step(&mut self) -> Result<(), Exception> {
        let inst = self.fetch()?;
        if inst.opcode().is_extension_f() {
            self.execute_real(inst)?;
            self.pc = add27(&self.pc, &imm(3));
            return Ok(());
        }
        if let Instruction::Csr {
            op,
            rd,
            csr: Csr::Mstatus,
            rs1,
        } = inst
        {
            self.execute_status(op, rd, rs1);
            self.pc = add27(&self.pc, &imm(3));
            return Ok(());
        }
        if inst.opcode().is_extension_b() || inst.opcode().is_privileged() {
            return Err(Exception::NotModelled(inst));
        }
        let x = |r: Reg| self.regs[r.index()].clone();
        let next = add27(&self.pc, &imm(3));
        let base_only = "extension \"B\" and privileged instructions are rejected above";
        match inst {
            Instruction::Reg { op, rd, rs1, rs2 } => {
                let v = alu::reg_op(op, &x(rs1), &x(rs2)).expect(base_only);
                self.write_reg(rd, v);
            }
            Instruction::Imm {
                op,
                rd,
                rs1,
                imm: i,
            } => {
                let v = alu::reg_op(op.reg_op(), &x(rs1), &imm(i)).expect(base_only);
                self.write_reg(rd, v);
            }
            Instruction::Div {
                op,
                mode,
                rd,
                rs1,
                rs2,
            } => {
                let (q, r) =
                    alu::divide(mode, &x(rs1), &x(rs2)).ok_or(Exception::IntegerDivideByZero)?;
                self.write_reg(rd, if op == DivOp::Div { q } else { r });
            }
            Instruction::Load {
                op,
                rd,
                rs1,
                imm: i,
            } => {
                let v = self.load(op, &add27(&x(rs1), &imm(i)))?;
                self.write_reg(rd, v);
            }
            Instruction::Store {
                op,
                rs2,
                rs1,
                imm: i,
            } => {
                self.store(op, &add27(&x(rs1), &imm(i)), &x(rs2))?;
            }
            Instruction::Jal { rd, imm: i } => {
                // 3 × imm18 is imm18 shifted up one trit.
                let target = add27(&self.pc, &imm(i).shl(1));
                self.write_reg(rd, next);
                self.pc = target;
                return Ok(());
            }
            Instruction::Jalr { rd, rs1, imm: i } => {
                let target = add27(&x(rs1), &imm(i));
                if !is_aligned(&target) {
                    return Err(Exception::InstructionAddressMisaligned);
                }
                self.write_reg(rd, next);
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
                let off = match x(rs1).compare(&x(rs2)) {
                    Trit::Neg => off_n,
                    Trit::Zero => off_z,
                    Trit::Pos => off_p,
                };
                self.pc = add27(&self.pc, &imm(off).shl(1));
                return Ok(());
            }
            Instruction::Upper { op, rd, imm: i } => {
                // imm18 × 3⁹ is imm18 shifted up nine trits.
                let upper = imm(i).shl(TRYTE);
                let v = match op {
                    UpperOp::Lui => upper,
                    UpperOp::Auipc => add27(&self.pc, &upper),
                };
                self.write_reg(rd, v);
            }
            Instruction::LrW { rd, rs1 } => {
                let v = self.load_reserved(&x(rs1))?;
                self.write_reg(rd, v);
            }
            Instruction::ScW { rd, rs1, rs2 } => {
                let v = self.store_conditional(&x(rs1), &x(rs2))?;
                self.write_reg(rd, v);
            }
            Instruction::Ecall => return Err(Exception::EnvironmentCall),
            Instruction::Ebreak => return Err(Exception::Breakpoint),
            Instruction::Wrap { .. }
            | Instruction::Bmul { .. }
            | Instruction::Bmulh { .. }
            | Instruction::Csr { .. }
            | Instruction::Real { .. }
            | Instruction::Fma { .. }
            | Instruction::Fsqrt { .. }
            | Instruction::Fcmp { .. }
            | Instruction::Ftow { .. }
            | Instruction::Wtof { .. }
            | Instruction::LoadReal { .. }
            | Instruction::StoreReal { .. }
            | Instruction::Sret
            | Instruction::Mret
            | Instruction::Wfi
            | Instruction::SfenceVma { .. } => {
                unreachable!("{base_only}")
            }
        }
        self.pc = next;
        Ok(())
    }

    /// Moves `pc` past an `ECALL` the environment has serviced (spec §9.4),
    /// which ends the reservation (spec §8.11).
    pub fn skip(&mut self) {
        self.pc = add27(&self.pc, &imm(3));
        self.reservation = None;
    }
}
