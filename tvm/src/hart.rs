//! A hart: one TISA processor's architectural state and its execution cycle.
//!
//! [`Hart::step`] runs one instruction as *fetch → decode → execute*. The
//! value computations come from [`tisa::semantics`]; this module only moves
//! values between registers, memory and `pc`. Every exception is detected
//! before the first write, so a trapping instruction has no effect.

use core::fmt;

use tisa::instruction::{Access, CsrOp, DivOp, RealOp, RegOp, UpperOp, Width};
use tisa::paging::{self, AccessKind, Context, PAGE_SIZE};
use tisa::privileged::{self, Csr, Interrupt, Mode, status};
use tisa::real::{self, F54, Format};
use tisa::semantics;
use tisa::ternary::pow3;
use tisa::{FReg, Instruction, Reg, Trit, Word};

use crate::access;
use crate::block::{self, Block, Blocks, Kind, Op};
use crate::bus::Bus;
use crate::csr::{Csrs, Reals};
use crate::trap::{Cause, Forbidden, Trap};

/// The 27 general-purpose registers (spec §2.1). Writes to `r0` are discarded.
///
/// The array has 32 entries so that 5 bits index it without a check. After
/// the 27 registers come entries that are not registers; [`block::DISCARD`]
/// takes what a block writes to `r0`.
#[derive(Clone)]
pub struct Registers([Word; 32]);

impl PartialEq for Registers {
    fn eq(&self, other: &Self) -> bool {
        self.0[..Reg::COUNT] == other.0[..Reg::COUNT]
    }
}

impl Eq for Registers {}

impl Registers {
    /// All registers zero.
    #[must_use]
    pub const fn new() -> Self {
        Self([Word::ZERO; 32])
    }

    /// Reads register `r`.
    #[must_use]
    #[inline]
    pub const fn get(&self, r: Reg) -> Word {
        self.0[r.index() & 31]
    }

    /// Writes register `r`; a write to `r0` is discarded.
    #[inline]
    pub const fn set(&mut self, r: Reg, value: Word) {
        if r.field() != 0 {
            self.0[r.index() & 31] = value;
        }
    }

    /// Reads entry `i`, as an [`Op`] names it.
    #[inline]
    const fn at(&self, i: u8) -> Word {
        self.0[(i & 31) as usize]
    }

    /// Writes entry `i`, as an [`Op`] names it: never `r0`.
    #[inline]
    const fn put(&mut self, i: u8, value: Word) {
        self.0[(i & 31) as usize] = value;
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

/// The 27 registers of real numbers (spec §13.4). Writes to `f0` are discarded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RealRegisters([F54; FReg::COUNT]);

impl RealRegisters {
    /// Reads register `r`.
    #[must_use]
    #[inline]
    pub const fn get(&self, r: FReg) -> F54 {
        self.0[r.index()]
    }

    /// Writes register `r`; a write to `f0` is discarded.
    #[inline]
    pub const fn set(&mut self, r: FReg, value: F54) {
        if r.field() != 0 {
            self.0[r.index()] = value;
        }
    }
}

/// A direct-mapped cache of decoded instruction words. Decoding is a pure
/// function of the word, so the cache never changes what a hart does; it
/// only saves time. Two caches always compare equal.
#[derive(Clone)]
struct DecodeCache(Vec<Option<(Word, Instruction)>>);

/// The number of entries of a [`DecodeCache`].
const DECODE_CACHE: usize = 4096;

impl DecodeCache {
    fn new() -> Self {
        Self(vec![None; DECODE_CACHE])
    }

    /// Decodes `word`, through the cache.
    fn decode(&mut self, word: Word) -> Result<Instruction, tisa::codec::DecodeError> {
        let slot = &mut self.0[(word.value().rem_euclid(DECODE_CACHE as i64)) as usize];
        if let Some((w, inst)) = *slot {
            if w == word {
                return Ok(inst);
            }
        }
        let inst = Instruction::decode(word)?;
        *slot = Some((word, inst));
        Ok(inst)
    }
}

impl PartialEq for DecodeCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for DecodeCache {}

impl core::fmt::Debug for DecodeCache {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("DecodeCache")
    }
}

/// One hardware thread: registers, program counter, privilege mode,
/// control registers and the reservation of `LR.W` (spec chapters 2, 7 and 8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hart {
    /// The general-purpose registers.
    pub regs: Registers,
    /// The registers of real numbers.
    pub reals: RealRegisters,
    pc: Word,
    mode: Mode,
    /// The control and status registers.
    pub csrs: Csrs,
    reservation: Option<Word>,
    decoded: DecodeCache,
    tlb: access::Tlb,
    waited: bool,
    blocks: Blocks,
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
            reals: RealRegisters::default(),
            pc,
            mode: Mode::Machine,
            csrs: Csrs::new(),
            reservation: None,
            decoded: DecodeCache::new(),
            tlb: access::Tlb::new(),
            waited: false,
            blocks: Blocks::default(),
        }
    }

    /// The same, and its `mhartid` is `number`.
    ///
    /// # Panics
    ///
    /// As [`Hart::new`].
    #[must_use]
    pub fn numbered(pc: Word, number: u8) -> Self {
        Self {
            csrs: Csrs::of_hart(number),
            ..Self::new(pc)
        }
    }

    /// The current privilege mode. A new hart is in M (spec §7.1).
    #[must_use]
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// The program counter.
    #[must_use]
    pub const fn pc(&self) -> Word {
        self.pc
    }

    /// Ends the reservation, as a transfer into RAM by a device does
    /// (spec §9.8).
    pub const fn clear_reservation(&mut self) {
        self.reservation = None;
    }

    /// The physical address of the word `LR.W` reserved, if the reservation
    /// still holds (spec §8.11).
    #[must_use]
    pub const fn reservation(&self) -> Option<Word> {
        self.reservation
    }

    /// Moves `pc` to the next instruction, as after an `ECALL` that the
    /// environment has serviced (spec §9.4). That ends the reservation
    /// (spec §8.11).
    pub fn skip(&mut self) {
        self.pc = self.pc.wrapping_add(3);
        self.reservation = None;
    }

    /// What address translation depends on in the current state (spec §8.1).
    #[must_use]
    pub fn translation(&self) -> Context {
        self.csrs.translation(self.mode)
    }

    /// The translation context with this hart's TLB.
    fn mmu(&self) -> access::Mmu<'_> {
        access::Mmu {
            ctx: self.translation(),
            tlb: Some(&self.tlb),
        }
    }

    /// Fetches and decodes the instruction at `pc` without executing it.
    ///
    /// # Errors
    ///
    /// Returns the *instruction-page-fault*, *instruction-access-fault* or
    /// *illegal-instruction* trap that executing it would raise.
    pub fn fetch(&self, bus: &impl Bus) -> Result<(Word, Instruction), Trap> {
        let pc = self.pc;
        let word = access::fetch(bus, &self.mmu(), pc).map_err(|cause| Trap {
            cause,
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
        self.csrs.tick();
        let pc = self.pc;
        let word = access::fetch(bus, &self.mmu(), pc).map_err(|cause| Trap {
            cause,
            pc,
            word: None,
        })?;
        let inst = self.decoded.decode(word).map_err(|e| Trap {
            cause: Cause::IllegalInstruction(e),
            pc,
            word: Some(word),
        })?;
        self.execute(bus, inst).map_err(|cause| Trap {
            cause,
            pc: self.pc,
            word: Some(word),
        })?;
        self.csrs.retire();
        Ok(())
    }

    /// Executes up to `budget` instructions in blocks (ADR-0056), and
    /// returns how many it did. It stops early at an instruction that only
    /// [`Hart::step`] can execute, and before doing anything of it: one that
    /// is not in blocks, would trap, or would use a device.
    ///
    /// It takes no interrupt. The caller makes sure that none would be taken
    /// before one of the `budget` instructions: none of them can change the
    /// CSRs or a device.
    pub fn run_blocks(&mut self, bus: &mut impl Bus, budget: u32) -> u32 {
        // The table is moved out, so that a block can be borrowed while the
        // hart changes.
        let mut blocks = core::mem::take(&mut self.blocks);
        let mut left = budget;
        // The page the last block was in, and where it is in memory.
        let (mut page, mut delta) = (0..0, 0);
        while left > 0 {
            let pc = self.pc.value();
            if !page.contains(&pc) {
                let Ok(pa) = access::translate(bus, &self.mmu(), self.pc, AccessKind::Fetch) else {
                    break;
                };
                let first = pc - paging::offset(self.pc);
                page = first..first + PAGE_SIZE;
                delta = pa.value() - pc;
            }
            // In the page, so a physical address that is a word.
            let Some(block) = blocks.get(bus, self.pc.wrapping_add(delta)) else {
                break;
            };
            let (done, go_on) = self.run_block(bus, block, left);
            left -= done;
            if !go_on {
                break;
            }
        }
        self.blocks = blocks;
        let done = budget - left;
        self.csrs.count(done);
        done
    }

    /// Executes the first `left` instructions of `block`, which is at `pc`,
    /// or those before the first that it cannot. Returns how many, and
    /// whether the instruction at the new `pc` may be in a block.
    #[allow(clippy::too_many_lines)] // one arm for each kind of instruction
    #[inline]
    fn run_block(&mut self, bus: &mut impl Bus, block: &Block, left: u32) -> (u32, bool) {
        let start = self.pc;
        let ctx = self.translation();
        let ram = bus.ram_mut();
        let count = block.ops.len().min(left as usize);
        // `pc` of instruction `i`, and after it.
        let at = |i: usize| start.wrapping_add(3 * i as i64);
        for (
            i,
            &Op {
                kind,
                rd,
                a,
                b,
                imm,
            },
        ) in block.ops[..count].iter().enumerate()
        {
            let x = self.regs.at(a);
            macro_rules! load {
                ($function:ident, $access:expr) => {{
                    let mmu = access::Mmu {
                        ctx,
                        tlb: Some(&self.tlb),
                    };
                    let ea = x.wrapping_add(imm.into());
                    match access::$function(ram, &mmu, $access, ea) {
                        Ok(value) => value,
                        Err(_) => return self.leave(at(i), i),
                    }
                }};
            }
            macro_rules! store {
                ($function:ident, $access:expr) => {{
                    let mmu = access::Mmu {
                        ctx,
                        tlb: Some(&self.tlb),
                    };
                    let ea = x.wrapping_add(imm.into());
                    let value = self.regs.at(b);
                    let Ok(written) = access::$function(ram, &mmu, $access, ea, value) else {
                        return self.leave(at(i), i);
                    };
                    self.stored(written);
                    if ram.take_code_written() {
                        // Perhaps the rest of this block: look it up again.
                        self.pc = at(i + 1);
                        return (i as u32 + 1, true);
                    }
                    continue;
                }};
            }
            let value = match kind {
                Kind::Addi => semantics::alu(RegOp::Add, x, imm.into()),
                Kind::Add => semantics::alu(RegOp::Add, x, self.regs.at(b)),
                Kind::Sub => semantics::alu(RegOp::Sub, x, self.regs.at(b)),
                Kind::Mul => semantics::alu(RegOp::Mul, x, self.regs.at(b)),
                Kind::Cmpi => semantics::alu(RegOp::Cmp, x, imm.into()),
                Kind::Bshi => semantics::alu(RegOp::Bsh, x, imm.into()),
                Kind::R(op) => semantics::alu(op, x, self.regs.at(b)),
                Kind::I(op) => semantics::alu(op, x, imm.into()),
                Kind::Div(op, mode) => {
                    let Some((q, r)) = semantics::divide(mode, x, self.regs.at(b)) else {
                        return self.leave(at(i), i);
                    };
                    if op == DivOp::Div { q } else { r }
                }
                Kind::Wrap => semantics::wrap_to(x, width(imm)),
                Kind::Bmul => semantics::binary_mul(x, self.regs.at(b), width(imm)),
                Kind::Bmulh => semantics::binary_mul_high(x, self.regs.at(b), width(imm)),
                Kind::Lw => load!(load, Access::Word),
                Kind::Lt => load!(load, Access::Tryte),
                Kind::Load(op) => load!(load_any, op.access()),
                Kind::Sw => store!(store, Access::Word),
                Kind::St => store!(store, Access::Tryte),
                Kind::Store(op) => store!(store_any, op.access()),
                Kind::Real => {
                    let inst = block.reals[imm as usize];
                    if self.real(ram, inst).is_err() {
                        return self.leave(at(i), i);
                    }
                    if ram.take_code_written() {
                        self.pc = at(i + 1);
                        return (i as u32 + 1, true);
                    }
                    continue;
                }
                Kind::Upper(op) => {
                    let offset = i64::from(imm) * 19_683;
                    let base = match op {
                        UpperOp::Lui => Word::ZERO,
                        UpperOp::Auipc => at(i),
                    };
                    base.wrapping_add(offset)
                }
                Kind::Jal => {
                    self.regs.put(rd, at(i + 1));
                    self.pc = at(i).wrapping_add(imm.into());
                    return (i as u32 + 1, true);
                }
                Kind::Jalr => {
                    let target = x.wrapping_add(imm.into());
                    if !target.is_aligned() {
                        return self.leave(at(i), i);
                    }
                    self.regs.put(rd, at(i + 1));
                    self.pc = target;
                    return (i as u32 + 1, true);
                }
                Kind::B3 => {
                    let [n, z, p] = block::offsets(imm);
                    let off = match x.cmp(&self.regs.at(b)) {
                        core::cmp::Ordering::Less => n,
                        core::cmp::Ordering::Equal => z,
                        core::cmp::Ordering::Greater => p,
                    };
                    self.pc = at(i).wrapping_add(3 * i64::from(off));
                    return (i as u32 + 1, true);
                }
            };
            self.regs.put(rd, value);
        }
        self.pc = at(count);
        (count as u32, count > 0)
    }

    /// Ends a block before its instruction `i`, at `pc`.
    const fn leave(&mut self, pc: Word, i: usize) -> (u32, bool) {
        self.pc = pc;
        (i as u32, false)
    }

    /// The mode a trap goes to (spec §7.5).
    #[must_use]
    pub fn trap_target(&self, trap: &Trap) -> Mode {
        let delegated = match trap.cause {
            Cause::Interrupt(i) => self.csrs.read(Csr::Mideleg).trit(i.number()) == Trit::Pos,
            ref cause => {
                let code = cause.code(self.mode);
                self.mode <= Mode::Supervisor
                    && u32::try_from(code)
                        .is_ok_and(|k| self.csrs.read(Csr::Medeleg).trit(k) == Trit::Pos)
            }
        };
        if delegated {
            Mode::Supervisor
        } else {
            Mode::Machine
        }
    }

    /// The trap vector `xtvec` of mode `target`: S or M.
    #[must_use]
    pub fn trap_vector(&self, target: Mode) -> Word {
        self.csrs.read(if target == Mode::Machine {
            Csr::Mtvec
        } else {
            Csr::Stvec
        })
    }

    /// The interrupt to take before the next instruction, if any (spec §7.6).
    #[must_use]
    pub fn pending_interrupt(&self) -> Option<Interrupt> {
        let ready = self.csrs.ready_mask();
        if ready == 0 {
            return None; // the common case, decided without whole-word trits
        }
        // Which ready interrupts a mode would take, as masks; then the first
        // in priority order.
        let delegated = self.csrs.delegated_mask();
        let mstatus = self.csrs.read(Csr::Mstatus);
        let takes = |target: Mode, enable: u32| {
            self.mode < target || (self.mode == target && mstatus.trit(enable) == Trit::Pos)
        };
        let to_s = if takes(Mode::Supervisor, status::SIE) {
            delegated
        } else {
            0
        };
        let to_m = if takes(Mode::Machine, status::MIE) {
            !delegated
        } else {
            0
        };
        let chosen = ready & (to_s | to_m);
        if chosen == 0 {
            return None;
        }
        Interrupt::PRIORITY
            .into_iter()
            .find(|i| chosen & (1 << i.number()) != 0)
    }

    /// Whether the last instruction was a `WFI`, and forgets it. A platform
    /// that waits for real uses it after each step.
    pub const fn take_wfi(&mut self) -> bool {
        core::mem::replace(&mut self.waited, false)
    }

    /// Whether some interrupt is ready, taken or not: what ends a `WFI`
    /// (spec §7.8).
    #[must_use]
    pub fn interrupt_ready(&self) -> bool {
        let (mip, mie) = (self.csrs.read(Csr::Mip), self.csrs.read(Csr::Mie));
        Interrupt::PRIORITY
            .iter()
            .any(|i| mip.trit(i.number()) == Trit::Pos && mie.trit(i.number()) == Trit::Pos)
    }

    /// Takes a trap: an exception that [`Hart::step`] returned, or an
    /// interrupt (with `pc` the next instruction to execute), as spec §7.7
    /// describes.
    pub fn take_trap(&mut self, trap: &Trap) {
        self.reservation = None;
        let target = self.trap_target(trap);
        let code = trap.cause.code(self.mode);
        let supervisor = target == Mode::Supervisor;
        let (ie, pie, pp) = if supervisor {
            (status::SIE, status::SPIE, status::SPP)
        } else {
            (status::MIE, status::MPIE, status::MPP)
        };
        self.csrs.set_trap(supervisor, trap.pc, code, trap.tval());
        let mstatus = self.csrs.read(Csr::Mstatus);
        self.csrs.set_status(pie, mstatus.trit(ie));
        self.csrs.set_status(ie, Trit::Zero);
        self.csrs.set_status(pp, self.mode.trit());
        self.mode = target;
        let vector = self.trap_vector(target);
        let base = vector.wrapping_add(-i64::from(vector.trit(0).value()));
        self.pc = match trap.cause {
            Cause::Interrupt(i) if vector.trit(0) == Trit::Pos => {
                base.wrapping_add(3 * i64::from(i.number()))
            }
            _ => base,
        };
    }

    /// `MRET` or `SRET` (spec §7.8), already checked against the mode.
    fn trap_return(&mut self, to: Mode) {
        let (ie, pie, pp, epc) = if to == Mode::Machine {
            (status::MIE, status::MPIE, status::MPP, Csr::Mepc)
        } else {
            (status::SIE, status::SPIE, status::SPP, Csr::Sepc)
        };
        let mstatus = self.csrs.read(Csr::Mstatus);
        self.mode = Mode::from_trit(mstatus.trit(pp));
        self.csrs.set_status(ie, mstatus.trit(pie));
        self.csrs.set_status(pie, Trit::Pos);
        self.csrs.set_status(pp, Mode::User.trit());
        self.pc = self.csrs.read(epc);
    }

    /// `MRET`, `SRET`, `WFI` (spec §7.8) and `SFENCE.VMA` (spec §8.10).
    /// `WFI` returns at once, as §7.8 allows. `SFENCE.VMA` empties the TLB,
    /// whatever page it names.
    fn system(&mut self, inst: Instruction) -> Result<(), Cause> {
        match inst {
            Instruction::Mret => {
                self.require(Mode::Machine, &inst)?;
                self.trap_return(Mode::Machine);
            }
            Instruction::Sret => {
                self.require(Mode::Supervisor, &inst)?;
                self.trap_return(Mode::Supervisor);
            }
            _ => {
                self.require(Mode::Supervisor, &inst)?;
                if matches!(inst, Instruction::SfenceVma { .. }) {
                    self.tlb.flush();
                }
                if matches!(inst, Instruction::Wfi) {
                    self.waited = true;
                }
                self.pc = self.pc.wrapping_add(3);
            }
        }
        Ok(())
    }

    /// Checks that the current mode is at least `needed` for `inst`.
    fn require(&self, needed: Mode, inst: &Instruction) -> Result<(), Cause> {
        if self.mode < needed {
            Err(Cause::Forbidden(Forbidden::Instruction(
                inst.opcode(),
                self.mode,
            )))
        } else {
            Ok(())
        }
    }

    /// `CSRRW`, `CSRRS`, `CSRRC` (spec §7.8). Returns the old value.
    fn csr_access(
        &mut self,
        op: CsrOp,
        csr: Csr,
        operand: Word,
        writes: bool,
    ) -> Result<Word, Cause> {
        if self.mode < csr.min_mode() {
            return Err(Cause::Forbidden(Forbidden::Csr(csr, self.mode)));
        }
        if writes && csr.is_read_only() {
            return Err(Cause::Forbidden(Forbidden::ReadOnly(csr)));
        }
        let old = self.csrs.read(csr);
        if writes {
            let base = self.csrs.read_for_update(csr);
            let new = match op {
                CsrOp::Csrrw => operand,
                CsrOp::Csrrs => privileged::set(base, operand),
                CsrOp::Csrrc => privileged::clear(base, operand),
            };
            self.csrs.write(csr, new);
        }
        Ok(old)
    }

    /// Ends the reservation if a store wrote a tryte of the reserved word
    /// (spec §8.11).
    #[allow(clippy::inline_always)] // after every store of a block
    #[inline(always)]
    fn stored(&mut self, written: access::Span) {
        if let Some(r) = self.reservation {
            let hit = |p: Word| (0..3).any(|i| r.wrapping_add(i) == p);
            if written.addresses().any(hit) {
                self.reservation = None;
            }
        }
    }

    /// `LR.W` and `SC.W` (spec §8.11). Returns the value for `rd`.
    fn atomic(&mut self, bus: &mut impl Bus, inst: Instruction) -> Result<Word, Cause> {
        let ctx = self.mmu();
        match inst {
            Instruction::LrW { rs1, .. } => {
                let pa = access::check_word(bus, &ctx, self.regs.get(rs1), AccessKind::Load)?;
                self.reservation = Some(pa);
                Ok(access::read_checked(bus, pa))
            }
            Instruction::ScW { rs1, rs2, .. } => {
                let pa = access::check_word(bus, &ctx, self.regs.get(rs1), AccessKind::Store)?;
                let held = self.reservation.take() == Some(pa);
                if held {
                    let value = self.regs.get(rs2);
                    access::write_checked(bus, pa, value);
                }
                Ok(if held {
                    Word::ZERO
                } else {
                    Word::new(1).expect("1")
                })
            }
            _ => unreachable!("only LR.W and SC.W are atomic"),
        }
    }

    /// An instruction of extension "F" (spec chapter 13), all but the step of `pc`.
    #[inline(never)]
    fn real(&mut self, bus: &mut impl Bus, inst: Instruction) -> Result<(), Cause> {
        if self.csrs.reals() == Reals::Off {
            return Err(Cause::Forbidden(Forbidden::Reals(inst.opcode())));
        }
        let x = |r: FReg| self.reals.get(r);
        let (fd, value) = match inst {
            Instruction::Real {
                op,
                format,
                fd,
                fs1,
                fs2,
            } => {
                let f = match op {
                    RealOp::Fadd => real::add,
                    RealOp::Fsub => real::sub,
                    RealOp::Fmul => real::mul,
                    RealOp::Fdiv => real::div,
                };
                (fd, f(x(fs1), x(fs2), format))
            }
            Instruction::Fma {
                format,
                fd,
                fs1,
                fs2,
                fs3,
            } => (fd, real::fma(x(fs1), x(fs2), x(fs3), format)),
            Instruction::Fsqrt { format, fd, fs1 } => (fd, real::sqrt(x(fs1), format)),
            Instruction::Wtof { format, fd, rs1 } => {
                (fd, real::from_word(self.regs.get(rs1), format))
            }
            Instruction::Fcmp { rd, fs1, fs2 } => {
                self.regs.set(rd, real::compare(x(fs1), x(fs2)));
                return Ok(());
            }
            Instruction::Ftow { mode, rd, fs1 } => {
                self.regs.set(rd, real::to_word(x(fs1), mode));
                return Ok(());
            }
            Instruction::LoadReal {
                format,
                fd,
                rs1,
                imm,
            } => {
                let ea = self.regs.get(rs1).wrapping_add(imm.into());
                let value = match format {
                    Format::F27 => F54::from_f27(access::load(bus, &self.mmu(), Access::Word, ea)?),
                    Format::F54 => {
                        let [low, high] =
                            access::check_double(bus, &self.mmu(), ea, AccessKind::Load)?;
                        let read = |pa| access::read_checked(bus, pa);
                        F54::from_words(read(high), read(low))
                    }
                };
                (fd, value)
            }
            Instruction::StoreReal {
                format,
                fs2,
                rs1,
                imm,
            } => {
                let ea = self.regs.get(rs1).wrapping_add(imm.into());
                let value = x(fs2);
                match format {
                    Format::F27 => {
                        let word = value.to_f27();
                        let written = access::store(bus, &self.mmu(), Access::Word, ea, word)?;
                        self.stored(written);
                    }
                    Format::F54 => {
                        let to = access::check_double(bus, &self.mmu(), ea, AccessKind::Store)?;
                        let (high, low) = value.to_words();
                        for (pa, word) in to.into_iter().zip([low, high]) {
                            access::write_checked(bus, pa, word);
                            self.stored(access::Span::word(pa));
                        }
                    }
                }
                return Ok(());
            }
            _ => unreachable!("only extension \"F\" has real numbers"),
        };
        if fd != FReg::ZERO {
            self.reals.set(fd, value);
            self.csrs.reals_changed();
        }
        Ok(())
    }

    /// Executes a decoded instruction at the current `pc`.
    ///
    /// # Errors
    ///
    /// Returns the exception the instruction raised, having changed nothing.
    #[expect(clippy::too_many_lines, reason = "one arm for each instruction")]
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
                (rd, access::load(bus, &self.mmu(), op.access(), ea)?)
            }
            Instruction::Store { op, rs2, rs1, imm } => {
                let ea = x(rs1).wrapping_add(imm.into());
                let written = access::store(bus, &self.mmu(), op.access(), ea, x(rs2))?;
                self.stored(written);
                (Reg::ZERO, Word::ZERO)
            }
            Instruction::LrW { rd, .. } | Instruction::ScW { rd, .. } => {
                (rd, self.atomic(bus, inst)?)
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
            Instruction::Csr { op, rd, csr, rs1 } => {
                let writes = op == CsrOp::Csrrw || rs1 != Reg::ZERO;
                (rd, self.csr_access(op, csr, x(rs1), writes)?)
            }
            Instruction::Real { .. }
            | Instruction::Fma { .. }
            | Instruction::Fsqrt { .. }
            | Instruction::Fcmp { .. }
            | Instruction::Ftow { .. }
            | Instruction::Wtof { .. }
            | Instruction::LoadReal { .. }
            | Instruction::StoreReal { .. } => {
                self.real(bus, inst)?;
                self.pc = next;
                return Ok(());
            }
            Instruction::Ecall => return Err(Cause::EnvironmentCall),
            Instruction::Ebreak => return Err(Cause::Breakpoint),
            Instruction::Mret
            | Instruction::Sret
            | Instruction::Wfi
            | Instruction::SfenceVma { .. } => return self.system(inst),
        };
        self.regs.set(rd, value);
        self.pc = next;
        Ok(())
    }
}

/// The width whose code an [`Op`] holds.
#[inline]
fn width(code: i32) -> Width {
    Width::from_code(code.into()).expect("taken from a width")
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

    /// A trap, and an `ECALL` the environment services, end the
    /// reservation of `LR.W` (spec §8.11).
    #[test]
    fn traps_end_the_reservation() {
        let lr = Instruction::LrW {
            rd: Reg::T0,
            rs1: Reg::A0,
        };
        let (mut hart, mut ram) = setup(&[lr, lr]);
        hart.regs.set(Reg::A0, w(BASE + 30));
        hart.step(&mut ram).unwrap();
        assert_eq!(hart.reservation(), Some(w(BASE + 30)));
        hart.take_trap(&Trap {
            cause: Cause::Breakpoint,
            pc: hart.pc(),
            word: None,
        });
        assert_eq!(hart.reservation(), None);
        let (mut hart, mut ram) = setup(&[lr, lr]);
        hart.regs.set(Reg::A0, w(BASE + 30));
        hart.step(&mut ram).unwrap();
        hart.skip();
        assert_eq!(hart.reservation(), None);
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
        // Only the cycle counter moves (spec §7.9).
        assert_eq!(hart.csrs.read(Csr::Cycle), w(1));
        assert_eq!(hart.csrs.read(Csr::Instret), Word::ZERO);
        let mut after = hart.clone();
        after.csrs = before.csrs.clone();
        assert_eq!(after, before);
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
