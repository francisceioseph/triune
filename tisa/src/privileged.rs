//! The privileged architecture (spec chapter 7): modes, control and status
//! registers, their fields, and the codes of traps.
//!
//! Like the rest of this crate, this module holds no state. It names the
//! registers and says which values each one can hold; the registers
//! themselves live in the emulator.

use core::fmt;

use crate::ternary::{Trit, Word};

/// A privilege mode, held as one trit (spec §7.1). A larger trit is a more
/// privileged mode, so modes compare as their trits do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i8)]
pub enum Mode {
    /// U, user: −1.
    User = -1,
    /// S, supervisor: 0.
    Supervisor = 0,
    /// M, machine: +1.
    Machine = 1,
}

impl Mode {
    /// The mode's trit.
    #[must_use]
    pub const fn trit(self) -> Trit {
        match self {
            Self::User => Trit::Neg,
            Self::Supervisor => Trit::Zero,
            Self::Machine => Trit::Pos,
        }
    }

    /// The mode held by trit `t`.
    #[must_use]
    pub const fn from_trit(t: Trit) -> Self {
        match t {
            Trit::Neg => Self::User,
            Trit::Zero => Self::Supervisor,
            Trit::Pos => Self::Machine,
        }
    }

    /// The mode's letter: `U`, `S` or `M`.
    #[must_use]
    pub const fn letter(self) -> char {
        match self {
            Self::User => 'U',
            Self::Supervisor => 'S',
            Self::Machine => 'M',
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.letter())
    }
}

/// Declares the [`Csr`] enum from one table of names and numbers.
macro_rules! csrs {
    ($($name:ident = $number:literal $hept:literal, $text:literal;)*) => {
        /// A control and status register (spec §7.2).
        ///
        /// The discriminant is the register's number.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr(i16)]
        pub enum Csr {
            $(
                #[doc = concat!("`", $text, "`, number `", $hept, "`.")]
                $name = $number,
            )*
        }

        impl Csr {
            /// Every assigned register.
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            /// The register's name, in lower case as the assembler writes it.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self { $(Self::$name => $text,)* }
            }

            /// The number as written in the specification, e.g. `0h901`.
            #[must_use]
            pub const fn hept(self) -> &'static str {
                match self { $(Self::$name => $hept,)* }
            }
        }
    };
}

csrs! {
    Sstatus = 1 "0h001", "sstatus";
    Sie = 4 "0h004", "sie";
    Stvec = 5 "0h005", "stvec";
    Sscratch = 28 "0h011", "sscratch";
    Sepc = 29 "0h012", "sepc";
    Scause = 30 "0h013", "scause";
    Stval = 31 "0h014", "stval";
    Sip = 32 "0h015", "sip";
    Satp = 55 "0h021", "satp";
    Mstatus = 6562 "0h901", "mstatus";
    Medeleg = 6563 "0h902", "medeleg";
    Mideleg = 6564 "0h903", "mideleg";
    Mie = 6565 "0h904", "mie";
    Mtvec = 6566 "0h905", "mtvec";
    Mscratch = 6589 "0h911", "mscratch";
    Mepc = 6590 "0h912", "mepc";
    Mcause = 6591 "0h913", "mcause";
    Mtval = 6592 "0h914", "mtval";
    Mip = 6593 "0h915", "mip";
    Mhartid = 8749 "0hC01", "mhartid";
    Cycle = -4373 "0hU01", "cycle";
    Instret = -4372 "0hU02", "instret";
}

/// The number of trits in a CSR number (spec §7.2).
pub const CSR_TRITS: u32 = 9;

impl Csr {
    /// The register's number.
    #[must_use]
    pub const fn number(self) -> i16 {
        self as i16
    }

    /// The register with number `n`, if one is assigned.
    #[must_use]
    pub fn from_number(n: i64) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|c| i64::from(c.number()) == n)
    }

    /// The register named `name`, in lower case.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|c| c.name() == name)
    }

    fn number_trit(self, i: u32) -> Trit {
        Word::new(self.number().into())
            .expect("a CSR number fits a word")
            .trit(i)
    }

    /// The lowest mode that may access the register: trit t8 of its number.
    #[must_use]
    pub fn min_mode(self) -> Mode {
        Mode::from_trit(self.number_trit(8))
    }

    /// Whether the register is read-only: trit t7 of its number.
    #[must_use]
    pub fn is_read_only(self) -> bool {
        self.number_trit(7) == Trit::Pos
    }
}

impl fmt::Display for Csr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Trits of `mstatus` and `sstatus` (spec §7.3).
pub mod status {
    /// `SIE`: interrupts enabled in S.
    pub const SIE: u32 = 0;
    /// `MIE`: interrupts enabled in M.
    pub const MIE: u32 = 1;
    /// `SPIE`: `SIE` before the last trap to S.
    pub const SPIE: u32 = 3;
    /// `MPIE`: `MIE` before the last trap to M.
    pub const MPIE: u32 = 4;
    /// `SPP`: the mode before the last trap to S.
    pub const SPP: u32 = 6;
    /// `MPP`: the mode before the last trap to M.
    pub const MPP: u32 = 7;
    /// `SUM`: S may access user pages (spec §8.7).
    pub const SUM: u32 = 8;
    /// `MXR`: loads may read execute-only pages (spec §8.7).
    pub const MXR: u32 = 9;
    /// `FS`: 0 if the registers of real numbers are off, T if they are on, 1 if one
    /// was written since (spec §13.7).
    pub const FS: u32 = 10;
    /// The trits that `sstatus` shows.
    pub const SSTATUS: [u32; 6] = [SIE, SPIE, SPP, SUM, MXR, FS];
}

/// Exception codes for `xcause` (spec §7.4).
pub mod cause {
    /// *instruction-address-misaligned*.
    pub const INSTRUCTION_ADDRESS_MISALIGNED: i64 = 1;
    /// *instruction-access-fault*.
    pub const INSTRUCTION_ACCESS_FAULT: i64 = 2;
    /// *illegal-instruction*.
    pub const ILLEGAL_INSTRUCTION: i64 = 3;
    /// *breakpoint*.
    pub const BREAKPOINT: i64 = 4;
    /// *load-address-misaligned*.
    pub const LOAD_ADDRESS_MISALIGNED: i64 = 5;
    /// *load-access-fault*.
    pub const LOAD_ACCESS_FAULT: i64 = 6;
    /// *store-address-misaligned*.
    pub const STORE_ADDRESS_MISALIGNED: i64 = 7;
    /// *store-access-fault*.
    pub const STORE_ACCESS_FAULT: i64 = 8;
    /// *environment-call* from U; from S and M add the mode trit.
    pub const ENVIRONMENT_CALL_FROM_U: i64 = 9;
    /// *environment-call* from M, which cannot be delegated.
    pub const ENVIRONMENT_CALL_FROM_M: i64 = 11;
    /// *integer-divide-by-zero*.
    pub const INTEGER_DIVIDE_BY_ZERO: i64 = 12;
    /// *invalid-octet*.
    pub const INVALID_OCTET: i64 = 13;
    /// *instruction-page-fault* (spec §8.9).
    pub const INSTRUCTION_PAGE_FAULT: i64 = 14;
    /// *load-page-fault*.
    pub const LOAD_PAGE_FAULT: i64 = 15;
    /// *store-page-fault*.
    pub const STORE_PAGE_FAULT: i64 = 16;
    /// The largest exception code assigned so far.
    pub const LAST: i64 = 16;
}

/// An interrupt (spec §7.4). Its number is its trit in `mie`, `mip` and
/// `mideleg`; its `xcause` is the number negated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Interrupt {
    /// S software interrupt.
    SupervisorSoftware = 1,
    /// M software interrupt.
    MachineSoftware = 2,
    /// S timer interrupt.
    SupervisorTimer = 3,
    /// M timer interrupt.
    MachineTimer = 4,
    /// S external interrupt.
    SupervisorExternal = 5,
    /// M external interrupt.
    MachineExternal = 6,
}

impl Interrupt {
    /// Every interrupt, in the order of priority of spec §7.6: the first wins.
    pub const PRIORITY: [Self; 6] = [
        Self::MachineExternal,
        Self::MachineSoftware,
        Self::MachineTimer,
        Self::SupervisorExternal,
        Self::SupervisorSoftware,
        Self::SupervisorTimer,
    ];

    /// The interrupt's number *n*: its trit in `mie` and `mip`.
    #[must_use]
    pub const fn number(self) -> u32 {
        self as u32
    }

    /// Its `xcause`: −*n*.
    #[must_use]
    pub const fn cause(self) -> i64 {
        -(self as i64)
    }

    /// Whether the interrupt belongs to S, and so can be delegated.
    #[must_use]
    pub const fn is_supervisor(self) -> bool {
        self.number() % 2 == 1
    }
}

/// The values a one-trit field may hold (spec §7.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Legal {
    /// 0 or 1.
    Flag,
    /// T or 0.
    UserOrSupervisor,
    /// Any trit.
    Any,
}

impl Legal {
    const fn allows(self, t: Trit) -> bool {
        match self {
            Self::Flag => !matches!(t, Trit::Neg),
            Self::UserOrSupervisor => !matches!(t, Trit::Pos),
            Self::Any => true,
        }
    }
}

/// The one-trit fields of `csr`, or `None` if the whole word is one field.
fn fields(csr: Csr) -> Option<Vec<(u32, Legal)>> {
    use Legal::{Any, Flag, UserOrSupervisor};
    let flags = |trits: &[u32]| trits.iter().map(|&i| (i, Flag)).collect();
    Some(match csr {
        Csr::Mstatus => vec![
            (status::SIE, Flag),
            (status::MIE, Flag),
            (status::SPIE, Flag),
            (status::MPIE, Flag),
            (status::SPP, UserOrSupervisor),
            (status::MPP, Any),
            (status::SUM, Flag),
            (status::MXR, Flag),
            (status::FS, Any),
        ],
        Csr::Sstatus => vec![
            (status::SIE, Flag),
            (status::SPIE, Flag),
            (status::SPP, UserOrSupervisor),
            (status::SUM, Flag),
            (status::MXR, Flag),
            (status::FS, Any),
        ],
        Csr::Medeleg => (1..=cause::LAST as u32)
            .filter(|&k| i64::from(k) != cause::ENVIRONMENT_CALL_FROM_M)
            .map(|k| (k, Flag))
            .collect(),
        Csr::Mideleg => flags(&[1, 3, 5]),
        Csr::Mie | Csr::Mip | Csr::Sie | Csr::Sip => flags(&[1, 2, 3, 4, 5, 6]),
        // The address trits t1–t26 are copied by `legalize`; t0 is the mode.
        Csr::Mtvec | Csr::Stvec => vec![(0, Flag)],
        // xepc: trit t0 always reads 0.
        Csr::Mepc | Csr::Sepc => vec![],
        // satp: the PPN t0–t17 is copied by `legalize`; t26 is MODE (spec §8.4).
        Csr::Satp => vec![(crate::paging::SATP_MODE, Flag)],
        _ => return None,
    })
}

/// The value `csr` holds after `value` is written to it, by the field rules of
/// spec §7.2: a field given a value it cannot hold stores 0, and trits outside
/// every field read 0. Views (`sstatus`, `sie`, `sip`) are legalized as if
/// every trit they show were writable; which trits are visible is up to the
/// caller.
#[must_use]
pub fn legalize(csr: Csr, value: Word) -> Word {
    let Some(fields) = fields(csr) else {
        return value;
    };
    let trits = value.to_trits();
    let mut out = [Trit::Zero; 27];
    // xtvec and xepc keep their address trits t1–t26 as they are.
    if matches!(csr, Csr::Mtvec | Csr::Stvec | Csr::Mepc | Csr::Sepc) {
        out[1..].copy_from_slice(&trits[1..]);
    }
    // satp keeps its root page number.
    if csr == Csr::Satp {
        let ppn = crate::paging::PPN_TRITS as usize;
        out[..ppn].copy_from_slice(&trits[..ppn]);
    }
    for (i, legal) in fields {
        let t = trits[i as usize];
        out[i as usize] = if legal.allows(t) { t } else { Trit::Zero };
    }
    Word::from_trits(&out)
}

/// The trit-by-trit *set* of `CSRRS` (spec §7.8): where `mask` has a non-zero
/// trit, the result takes it; elsewhere it keeps `old`.
#[must_use]
pub fn set(old: Word, mask: Word) -> Word {
    old.tritwise(mask, |c, m| if m == Trit::Zero { c } else { m })
}

/// The trit-by-trit *clear* of `CSRRC` (spec §7.8): where `mask` has a
/// non-zero trit, the result is 0; elsewhere it keeps `old`.
#[must_use]
pub fn clear(old: Word, mask: Word) -> Word {
    old.tritwise(mask, |c, m| if m == Trit::Zero { c } else { Trit::Zero })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notation::parse_int;

    fn w(v: i128) -> Word {
        Word::new(v).unwrap()
    }

    #[test]
    fn numbers_match_heptavintimal_in_spec() {
        for &csr in Csr::ALL {
            assert_eq!(parse_int(csr.hept()), Ok(i128::from(csr.number())), "{csr}");
            assert_eq!(Csr::from_number(csr.number().into()), Some(csr));
            assert_eq!(Csr::from_name(csr.name()), Some(csr));
            assert_eq!(csr.number_trit(6), Trit::Zero, "{csr}: t6 is 0");
            assert_ne!(csr.number_trit(7), Trit::Neg, "{csr}: t7 = T is reserved");
        }
        assert_eq!(Csr::from_number(0), None);
    }

    #[test]
    fn number_trits_give_mode_and_access() {
        assert_eq!(Csr::Mstatus.min_mode(), Mode::Machine);
        assert!(!Csr::Mstatus.is_read_only());
        assert_eq!(Csr::Sepc.min_mode(), Mode::Supervisor);
        assert_eq!(Csr::Mhartid.min_mode(), Mode::Machine);
        assert!(Csr::Mhartid.is_read_only());
        assert_eq!(Csr::Cycle.min_mode(), Mode::User);
        assert!(Csr::Instret.is_read_only());
    }

    #[test]
    fn modes_compare_by_trit() {
        assert!(Mode::User < Mode::Supervisor && Mode::Supervisor < Mode::Machine);
        for m in [Mode::User, Mode::Supervisor, Mode::Machine] {
            assert_eq!(Mode::from_trit(m.trit()), m);
        }
    }

    #[test]
    fn set_and_clear_work_trit_by_trit() {
        // old = 0t1T0 (= 6), mask = 0tT01 (= −8).
        let old = w(6);
        let mask = w(-8);
        // set: t0 ← 1, t1 kept (T), t2 ← T: 0tTT1 (= −11).
        assert_eq!(set(old, mask), w(-11));
        // clear: t0 ← 0, t1 kept (T), t2 ← 0: 0tT0 (= −3).
        assert_eq!(clear(old, mask), w(-3));
        assert_eq!(set(old, Word::ZERO), old);
        assert_eq!(clear(old, Word::ZERO), old);
    }

    #[test]
    fn illegal_field_values_store_zero() {
        // mstatus with every trit T: SIE, MIE, SPIE, MPIE store 0, SPP keeps
        // T, MPP keeps T; trits outside the fields read 0.
        let all_neg = Word::from_trits(&[Trit::Neg; 27]);
        let s = legalize(Csr::Mstatus, all_neg);
        assert_eq!(s.trit(status::SPP), Trit::Neg);
        assert_eq!(s.trit(status::MPP), Trit::Neg);
        // 0tT00TT000000 (= −61965): FS, MPP and SPP are T, the rest 0.
        assert_eq!(s, w(-61965));
        // SPP = 1 is not a mode S can return to: it stores 0.
        assert_eq!(legalize(Csr::Mstatus, w(729)), Word::ZERO);
        // mtvec keeps its address and a mode 1; mode T stores 0.
        assert_eq!(legalize(Csr::Mtvec, w(19684)), w(19684));
        assert_eq!(legalize(Csr::Mtvec, w(19682)), w(19683));
        // mepc never holds a misaligned address.
        assert_eq!(legalize(Csr::Mepc, w(19684)), w(19683));
        // medeleg cannot delegate environment-call from M (trit 11).
        assert_eq!(legalize(Csr::Medeleg, w(3_i128.pow(11))), Word::ZERO);
        // satp keeps PPN and MODE 1; t18–t25 read 0; MODE T stores 0.
        // 3²⁶ + 3¹⁸ + 10 (= 2542253248828) → 3²⁶ + 10 (= 2541865828339).
        assert_eq!(
            legalize(Csr::Satp, w(2_542_253_248_828)),
            w(2_541_865_828_339)
        );
        assert_eq!(legalize(Csr::Satp, w(-2_541_865_828_319)), w(10));
        // medeleg delegates the page faults (trits 14 … 16).
        assert_eq!(legalize(Csr::Medeleg, w(3_i128.pow(16))), w(3_i128.pow(16)));
        // mscratch holds any word.
        assert_eq!(legalize(Csr::Mscratch, w(-12345)), w(-12345));
    }

    #[test]
    fn interrupts_follow_the_spec_numbering() {
        assert_eq!(Interrupt::MachineTimer.cause(), -4);
        assert!(Interrupt::SupervisorTimer.is_supervisor());
        assert!(!Interrupt::MachineExternal.is_supervisor());
        assert_eq!(Interrupt::PRIORITY[0], Interrupt::MachineExternal);
    }
}
