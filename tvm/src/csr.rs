//! The control and status registers of one hart (spec §7.2–§7.6 and §8.4).
//!
//! Which values a register can hold comes from [`tisa::privileged`]; this
//! module keeps the values and implements the views: `sstatus`, `sie` and
//! `sip` show part of `mstatus`, `mie` and `mip`.

use tisa::paging::Context;
use tisa::privileged::{self, Csr, Interrupt, Mode, status};
use tisa::{Trit, Word};

/// The trits of `mip` that software in M may write: the S interrupts (spec §7.6).
const MIP_WRITABLE: [u32; 3] = [1, 3, 5];
/// The trit of `sip` that software in S may write: S software (spec §7.6).
const SIP_WRITABLE: [u32; 1] = [Interrupt::SupervisorSoftware.number()];
/// The interrupt trits of `mie` and `mip`.
const INTERRUPTS: [u32; 6] = [1, 2, 3, 4, 5, 6];
/// The trit of S external, which the platform may also hold (spec §7.6).
const SEIP: u32 = Interrupt::SupervisorExternal.number();

/// Bit *n* set for each *n* in 1 … 6 whose trit is 1 in `w`.
fn interrupt_bits(w: Word) -> u8 {
    let mut v = w.value();
    let mut bits = 0;
    for n in 0..=6 {
        let t = (v + 1).rem_euclid(3) - 1;
        if t == 1 && n > 0 {
            bits |= 1 << n;
        }
        v = (v - t) / 3;
    }
    bits
}

/// Copies the trits `which` of `from` into `into`.
fn merge(into: Word, from: Word, which: impl IntoIterator<Item = u32>) -> Word {
    let mut trits = into.to_trits();
    let from = from.to_trits();
    for i in which {
        trits[i as usize] = from[i as usize];
    }
    Word::from_trits(&trits)
}

/// Keeps only the trits `which` of `value`; the others become 0.
fn only(value: Word, which: impl IntoIterator<Item = u32>) -> Word {
    merge(Word::ZERO, value, which)
}

/// The registers. Every one is 0 after reset (spec §9.3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Csrs {
    mstatus: Word,
    medeleg: Word,
    mideleg: Word,
    mie: Word,
    mip: Word,
    mtvec: Word,
    mscratch: Word,
    mepc: Word,
    mcause: Word,
    mtval: Word,
    stvec: Word,
    sscratch: Word,
    sepc: Word,
    scause: Word,
    stval: Word,
    satp: Word,
    cycle: Word,
    instret: Word,
    /// The hart's number, `mhartid`.
    number: Word,
    /// Whether the platform holds S external pending (spec §7.6), on top
    /// of the trit software wrote in `mip`.
    external: bool,
    /// `mip`, `mie` and `mideleg` as bit masks, kept in step with them: the
    /// hart checks interrupts before every instruction.
    masks: [u8; 3],
    /// What address translation takes from `satp` and `mstatus`, kept in
    /// step with them: the hart needs it for every access to memory.
    translation: Translation,
    /// `FS` of `mstatus`, kept in step with it: every instruction of extension "F"
    /// looks at it.
    reals: Reals,
}

/// What `FS` says of the registers of real numbers (spec §13.7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reals {
    /// 0: they are off.
    #[default]
    Off,
    /// T: on, and as they were when `FS` was written.
    Unchanged,
    /// 1: on, and one was written since.
    Changed,
}

/// The fields of `satp` and `mstatus` that translation depends on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Translation {
    /// The page of the root table, if `satp.MODE` is 1.
    root: Option<i64>,
    sum: bool,
    mxr: bool,
}

impl Csrs {
    /// All registers 0.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// All registers 0, in hart `number`.
    #[must_use]
    pub fn of_hart(number: u8) -> Self {
        Self {
            number: Word::from(i32::from(number)),
            ..Self::default()
        }
    }

    /// The trits of `mideleg` that are 1: the interrupts delegated to S.
    fn delegated(&self) -> impl Iterator<Item = u32> + '_ {
        INTERRUPTS
            .into_iter()
            .filter(|&n| self.mideleg.trit(n) == Trit::Pos)
    }

    /// Reads a register, as `CSRRx` does. Access checks are the caller's.
    #[must_use]
    pub fn read(&self, csr: Csr) -> Word {
        match csr {
            Csr::Mstatus => self.mstatus,
            Csr::Sstatus => only(self.mstatus, status::SSTATUS),
            Csr::Medeleg => self.medeleg,
            Csr::Mideleg => self.mideleg,
            Csr::Mie => self.mie,
            Csr::Sie => only(self.mie, self.delegated()),
            Csr::Mip => self.mip_seen(),
            Csr::Sip => only(self.mip_seen(), self.delegated()),
            Csr::Mtvec => self.mtvec,
            Csr::Stvec => self.stvec,
            Csr::Mscratch => self.mscratch,
            Csr::Sscratch => self.sscratch,
            Csr::Mepc => self.mepc,
            Csr::Sepc => self.sepc,
            Csr::Mcause => self.mcause,
            Csr::Scause => self.scause,
            Csr::Mtval => self.mtval,
            Csr::Stval => self.stval,
            Csr::Satp => self.satp,
            Csr::Mhartid => self.number,
            Csr::Cycle => self.cycle,
            Csr::Instret => self.instret,
        }
    }

    /// `mip` as software reads it: what software wrote, with S external
    /// also 1 while the platform holds it.
    fn mip_seen(&self) -> Word {
        if self.external {
            let mut trits = self.mip.to_trits();
            trits[SEIP as usize] = Trit::Pos;
            Word::from_trits(&trits)
        } else {
            self.mip
        }
    }

    /// The value `CSRRS` and `CSRRC` start from: as [`Csrs::read`], except
    /// that `mip` and `sip` show S external as software wrote it (spec §7.6).
    #[must_use]
    pub fn read_for_update(&self, csr: Csr) -> Word {
        match csr {
            Csr::Mip => self.mip,
            Csr::Sip => only(self.mip, self.delegated()),
            _ => self.read(csr),
        }
    }

    /// Writes a register, as `CSRRx` does: the value passes through the
    /// field rules, and a view changes only the trits it shows. Writes to a
    /// read-only register are ignored; refusing them is the caller's job.
    pub fn write(&mut self, csr: Csr, value: Word) {
        self.write_field(csr, value);
        self.refresh();
    }

    fn refresh(&mut self) {
        self.masks = [
            interrupt_bits(self.mip),
            interrupt_bits(self.mie),
            interrupt_bits(self.mideleg),
        ];
        // S translates if any mode does, so it shows the root.
        let has = |trit| self.mstatus.trit(trit) == Trit::Pos;
        let ctx = Context::new(
            Mode::Supervisor,
            self.satp,
            has(status::SUM),
            has(status::MXR),
        );
        self.translation = Translation {
            root: ctx.root,
            sum: ctx.sum,
            mxr: ctx.mxr,
        };
        self.reals = match self.mstatus.trit(status::FS) {
            Trit::Zero => Reals::Off,
            Trit::Neg => Reals::Unchanged,
            Trit::Pos => Reals::Changed,
        };
    }

    /// What `FS` says.
    #[must_use]
    #[inline]
    pub const fn reals(&self) -> Reals {
        self.reals
    }

    /// Notes in `FS` that a register of real numbers was written.
    #[inline]
    pub(crate) fn reals_changed(&mut self) {
        if self.reals != Reals::Changed {
            self.set_status(status::FS, Trit::Pos);
            self.reals = Reals::Changed;
        }
    }

    /// What address translation depends on in `mode` (spec §8.1).
    #[must_use]
    #[inline]
    pub fn translation(&self, mode: Mode) -> Context {
        let Translation { root, sum, mxr } = self.translation;
        Context {
            root: if mode == Mode::Machine { None } else { root },
            mode,
            sum,
            mxr,
        }
    }

    fn write_field(&mut self, csr: Csr, value: Word) {
        let value = privileged::legalize(csr, value);
        match csr {
            Csr::Mstatus => self.mstatus = value,
            Csr::Sstatus => self.mstatus = merge(self.mstatus, value, status::SSTATUS),
            Csr::Medeleg => self.medeleg = value,
            Csr::Mideleg => self.mideleg = value,
            Csr::Mie => self.mie = value,
            Csr::Sie => {
                let delegated: Vec<u32> = self.delegated().collect();
                self.mie = merge(self.mie, value, delegated);
            }
            Csr::Mip => self.mip = merge(self.mip, value, MIP_WRITABLE),
            Csr::Sip => {
                let writable: Vec<u32> = self
                    .delegated()
                    .filter(|n| SIP_WRITABLE.contains(n))
                    .collect();
                self.mip = merge(self.mip, value, writable);
            }
            Csr::Mtvec => self.mtvec = value,
            Csr::Stvec => self.stvec = value,
            Csr::Mscratch => self.mscratch = value,
            Csr::Sscratch => self.sscratch = value,
            Csr::Mepc => self.mepc = value,
            Csr::Sepc => self.sepc = value,
            Csr::Mcause => self.mcause = value,
            Csr::Scause => self.scause = value,
            Csr::Mtval => self.mtval = value,
            Csr::Stval => self.stval = value,
            Csr::Satp => self.satp = value,
            Csr::Mhartid | Csr::Cycle | Csr::Instret => {}
        }
    }

    /// The interrupts that are both pending (in `mip`, as software reads it)
    /// and enabled (in `mie`), as a bit mask: bit *n* for interrupt *n*.
    /// This is what the hart checks before every instruction, so it avoids
    /// converting whole words to trits.
    #[must_use]
    pub fn ready_mask(&self) -> u8 {
        let mut pending = self.masks[0];
        if self.external {
            pending |= 1 << SEIP;
        }
        pending & self.masks[1]
    }

    /// The interrupts delegated to S, as a bit mask: bit *n* for interrupt *n*.
    #[must_use]
    pub const fn delegated_mask(&self) -> u8 {
        self.masks[2]
    }

    /// Sets or clears an interrupt's pending trit in `mip`, as the platform
    /// does for the M interrupts (spec §7.6).
    pub fn set_pending(&mut self, interrupt: Interrupt, pending: bool) {
        if self.shows_pending(interrupt) == pending {
            return;
        }
        let t = if pending { Trit::Pos } else { Trit::Zero };
        let mut trits = self.mip.to_trits();
        trits[interrupt.number() as usize] = t;
        self.mip = Word::from_trits(&trits);
        self.refresh();
    }

    /// Whether `mip` shows `interrupt` pending, as [`Csrs::set_pending`]
    /// left it.
    #[must_use]
    pub const fn shows_pending(&self, interrupt: Interrupt) -> bool {
        self.masks[0] >> interrupt.number() & 1 == 1
    }

    /// Holds or releases S external, as the platform's interrupt controller
    /// does (spec §7.6, §9.8).
    pub const fn set_external(&mut self, pending: bool) {
        self.external = pending;
    }

    /// Counts one cycle (spec §7.9).
    pub fn tick(&mut self) {
        self.cycle = self.cycle.wrapping_add(1);
    }

    /// Counts `n` cycles in which `n` instructions retired (spec §7.9).
    pub fn count(&mut self, n: u32) {
        self.cycle = self.cycle.wrapping_add(n.into());
        self.instret = self.instret.wrapping_add(n.into());
    }

    /// Counts one instruction retired (spec §7.9).
    pub fn retire(&mut self) {
        self.instret = self.instret.wrapping_add(1);
    }

    /// Changes one trit of `mstatus`, as a trap or an `xRET` does: never
    /// `SUM` or `MXR`, which `translation` copies, nor `FS` alone.
    pub(crate) fn set_status(&mut self, trit: u32, value: Trit) {
        let mut trits = self.mstatus.to_trits();
        trits[trit as usize] = value;
        self.mstatus = Word::from_trits(&trits);
    }

    /// Writes the registers a trap sets, bypassing the field rules (the
    /// hardware only writes values the fields can hold).
    pub(crate) fn set_trap(&mut self, supervisor: bool, epc: Word, cause: i64, tval: Word) {
        let cause = Word::new(cause.into()).expect("a cause code fits a word");
        if supervisor {
            (self.sepc, self.scause, self.stval) = (epc, cause, tval);
        } else {
            (self.mepc, self.mcause, self.mtval) = (epc, cause, tval);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(v: i128) -> Word {
        Word::new(v).unwrap()
    }

    #[test]
    fn sstatus_is_a_view_of_mstatus() {
        let mut c = Csrs::new();
        // MIE (t1) and SIE (t0) set through mstatus: 0t11 (= 4).
        c.write(Csr::Mstatus, w(4));
        assert_eq!(c.read(Csr::Sstatus), w(1), "sstatus shows only SIE");
        // Clearing sstatus leaves MIE alone.
        c.write(Csr::Sstatus, Word::ZERO);
        assert_eq!(c.read(Csr::Mstatus), w(3));
    }

    #[test]
    fn sie_and_sip_show_only_delegated_interrupts() {
        let mut c = Csrs::new();
        // Enable every interrupt: trits 1 … 6, 0t1111110 (= 1092).
        c.write(Csr::Mie, w(1092));
        assert_eq!(c.read(Csr::Sie), Word::ZERO);
        // Delegate the S timer (trit 3, = 27).
        c.write(Csr::Mideleg, w(27));
        assert_eq!(c.read(Csr::Sie), w(27));
        // S software (trit 1) is not delegated, so S cannot raise it.
        c.write(Csr::Sip, w(3));
        assert_eq!(c.read(Csr::Mip), Word::ZERO);
    }

    #[test]
    fn mip_m_trits_belong_to_the_platform() {
        let mut c = Csrs::new();
        // Software writes every trit; only 1, 3 and 5 change: 0t101010 (= 273).
        c.write(Csr::Mip, w(1092));
        assert_eq!(c.read(Csr::Mip), w(273));
        c.set_pending(Interrupt::MachineTimer, true);
        assert_eq!(c.read(Csr::Mip).trit(4), Trit::Pos);
    }

    #[test]
    fn the_platform_holds_s_external_apart_from_software() {
        let mut c = Csrs::new();
        // Delegate S external (trit 5, = 243) so that sip shows it.
        c.write(Csr::Mideleg, w(243));
        c.set_external(true);
        assert_eq!(c.read(Csr::Mip), w(243));
        assert_eq!(c.read(Csr::Sip), w(243));
        // Software clears its own trit; the platform still holds it.
        c.write(Csr::Mip, Word::ZERO);
        assert_eq!(c.read(Csr::Mip), w(243));
        assert_eq!(c.read_for_update(Csr::Mip), Word::ZERO);
        c.set_external(false);
        assert_eq!(c.read(Csr::Mip), Word::ZERO);
        // What software wrote stays when the platform lets go.
        c.write(Csr::Mip, w(243));
        assert_eq!(c.read(Csr::Mip), w(243));
    }

    #[test]
    fn read_only_registers_ignore_writes() {
        let mut c = Csrs::new();
        c.tick();
        c.write(Csr::Cycle, w(100));
        assert_eq!(c.read(Csr::Cycle), w(1));
        assert_eq!(c.read(Csr::Mhartid), Word::ZERO);
    }
}
