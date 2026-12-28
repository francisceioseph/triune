//! Address translation (spec chapter 8): pages, `satp`, page-table entries,
//! permissions and the walk.
//!
//! The walk reads memory, but this crate has none: [`translate`] takes a
//! function that reads a physical word, so the emulator and the tests can
//! each supply their own memory.

use crate::privileged::Mode;
use crate::ternary::{max_value, pow3, split, wrap};
use crate::{Trit, Word};

/// The number of trits in a page offset: a page is 3⁷ trytes (spec §8.2).
pub const PAGE_TRITS: u32 = 7;
/// The number of trytes in a page: 3⁷ = 2 187.
pub const PAGE_SIZE: i64 = 2187;
/// The number of trits in a page number, virtual or physical (spec §8.3).
pub const PPN_TRITS: u32 = 18;
/// The number of trits in one table index.
pub const INDEX_TRITS: u32 = 6;
/// The number of levels of page tables.
pub const LEVELS: u32 = 3;
/// The trit of `satp` that holds `MODE` (spec §8.4).
pub const SATP_MODE: u32 = 26;

/// The page number of `addr`: ⌊addr / 3⁷⌋ (spec §8.2).
#[must_use]
#[inline]
pub const fn page(addr: Word) -> i64 {
    // Moving every address up by a whole number of pages leaves one
    // unsigned division, which needs no correction for negative ones.
    const UP: i64 = Word::MAX.value() / PAGE_SIZE + 1;
    ((addr.value() + UP * PAGE_SIZE) as u64 / PAGE_SIZE as u64) as i64 - UP
}

/// The offset of `addr` in its page, 0 … 2 186.
#[must_use]
#[inline]
pub const fn offset(addr: Word) -> i64 {
    addr.value().rem_euclid(PAGE_SIZE)
}

/// Whether `addr` is a valid virtual address: its page number fits 18 trits
/// (spec §8.3).
#[must_use]
pub const fn is_valid(addr: Word) -> bool {
    page(addr).unsigned_abs() as i128 <= max_value(PPN_TRITS)
}

/// The index of a page number at `level`: trits 6 × level … 6 × level + 5,
/// read as a balanced number in −364 … 364.
#[must_use]
pub const fn index(page: i64, level: u32) -> i64 {
    let (high, _) = split(page as i128, INDEX_TRITS * level);
    wrap(high, INDEX_TRITS) as i64
}

/// The address of the entry for `index` in the table in physical page
/// `table`: table × 3⁷ + 3 × (index + 364) (spec §8.5).
#[must_use]
pub fn entry_address(table: i64, index: i64) -> Word {
    let offset = 3 * (i128::from(index) + max_value(INDEX_TRITS));
    Word::new(i128::from(table) * i128::from(PAGE_SIZE) + offset)
        .expect("an 18-trit page number gives a word address")
}

/// The flag trits of a page-table entry (spec §8.5).
pub mod flag {
    /// `V`: valid.
    pub const V: u32 = 0;
    /// `R`: readable.
    pub const R: u32 = 1;
    /// `W`: writable.
    pub const W: u32 = 2;
    /// `X`: executable.
    pub const X: u32 = 3;
    /// `U`: accessible in U.
    pub const U: u32 = 4;
    /// `G`: global, ignored.
    pub const G: u32 = 5;
    /// `A`: accessed.
    pub const A: u32 = 6;
    /// `D`: dirty.
    pub const D: u32 = 7;
    /// The reserved trit, which must be 0.
    pub const RESERVED: u32 = 8;
    /// The number of flag trits: the `PPN` starts above them.
    pub const TRITS: u32 = 9;
}

/// A page-table entry (spec §8.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pte(pub Word);

impl Pte {
    /// The entry for physical page `ppn` with the flag trits `flags` set to 1.
    ///
    /// # Panics
    ///
    /// Panics if `ppn` does not fit 18 trits.
    #[must_use]
    pub fn new(ppn: i64, flags: &[u32]) -> Self {
        assert!(
            i128::from(ppn.unsigned_abs()) <= max_value(PPN_TRITS),
            "a PPN has 18 trits"
        );
        let low: i128 = flags.iter().map(|&f| pow3(f)).sum();
        Self(Word::new(i128::from(ppn) * pow3(flag::TRITS) + low).expect("an entry is a word"))
    }

    /// The physical page number: trits t9–t26.
    #[must_use]
    #[inline]
    pub const fn ppn(self) -> i64 {
        split(self.0.value() as i128, flag::TRITS).0 as i64
    }

    /// Whether flag trit `f` is 1.
    #[must_use]
    #[inline]
    pub const fn has(self, f: u32) -> bool {
        matches!(self.0.trit(f), Trit::Pos)
    }

    /// Whether the entry is valid: `V` = 1, no flag is T, the reserved trit
    /// is 0, and not `W` without `R`; and, for a pointer, `U` = `A` = `D` = 0.
    #[must_use]
    pub fn is_valid(self) -> bool {
        let any_t = (0..flag::RESERVED).any(|f| self.0.trit(f) == Trit::Neg);
        let ok = self.has(flag::V)
            && !any_t
            && self.0.trit(flag::RESERVED) == Trit::Zero
            && (!self.has(flag::W) || self.has(flag::R));
        ok && !(self.is_pointer() && (self.has(flag::U) || self.has(flag::A) || self.has(flag::D)))
    }

    /// Whether a valid entry points to the next table: `R` = `W` = `X` = 0.
    #[must_use]
    pub const fn is_pointer(self) -> bool {
        !self.has(flag::R) && !self.has(flag::W) && !self.has(flag::X)
    }
}

/// The kind of access being translated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessKind {
    /// An instruction fetch.
    Fetch,
    /// A load, or `LR.W`.
    Load,
    /// A store, or `SC.W`.
    Store,
}

/// Why a translation failed (spec §8.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// A page fault: an invalid address, entry or permission.
    Page,
    /// An entry could not be read: nothing is behind its address.
    Access,
}

/// What translation depends on: `satp`, the mode, and `SUM` and `MXR`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    /// The page number of the root table, or `None` when addresses are not
    /// translated (mode M, or `satp.MODE` = 0).
    pub root: Option<i64>,
    /// The mode the access is made in.
    pub mode: Mode,
    /// `mstatus.SUM`.
    pub sum: bool,
    /// `mstatus.MXR`.
    pub mxr: bool,
}

impl Context {
    /// No translation: every address is physical.
    pub const BARE: Self = Self {
        root: None,
        mode: Mode::Machine,
        sum: false,
        mxr: false,
    };

    /// The context of a hart in `mode` with these values of `satp` and
    /// `mstatus` (spec §8.1).
    #[must_use]
    pub fn new(mode: Mode, satp: Word, sum: bool, mxr: bool) -> Self {
        let translated = mode != Mode::Machine && satp.trit(SATP_MODE) == Trit::Pos;
        Self {
            root: translated.then(|| wrap(satp.value().into(), PPN_TRITS) as i64),
            mode,
            sum,
            mxr,
        }
    }

    /// What permissions depend on, as a number in 0 … 5: U with and without
    /// `MXR`, then the other modes with each `SUM` and `MXR`. `SUM` does not
    /// matter in U (spec §8.7).
    #[inline]
    const fn class(&self) -> u32 {
        match self.mode {
            Mode::User => self.mxr as u32,
            _ => 2 + self.mxr as u32 + 2 * self.sum as u32,
        }
    }

    /// Whether the mode is U, `SUM` and `MXR` of a class.
    const fn of_class(class: u32) -> (bool, bool, bool) {
        if class < 2 {
            (true, false, class == 1)
        } else {
            (false, class >= 4, class % 2 == 1)
        }
    }

    /// Whether the leaf `pte` allows an access of `kind` (spec §8.7).
    fn allows(&self, pte: Pte, kind: AccessKind) -> bool {
        let kind_ok = match kind {
            AccessKind::Fetch => pte.has(flag::X),
            AccessKind::Load => pte.has(flag::R) || (self.mxr && pte.has(flag::X)),
            AccessKind::Store => pte.has(flag::W),
        };
        let mode_ok = match self.mode {
            Mode::User => pte.has(flag::U),
            _ => !pte.has(flag::U) || (self.sum && kind != AccessKind::Fetch),
        };
        kind_ok && mode_ok
    }
}

/// A leaf entry made ready for use: where its page starts, and which
/// accesses it allows in every context. It answers as [`leaf`] does, with
/// one test of a bit, so it is what a TLB keeps (spec §8.10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    /// What to add to a virtual address in the page to get the physical one.
    delta: i64,
    /// Bit 3 × class + kind is set if a context of that class allows an
    /// access of that kind.
    allowed: u32,
}

impl Mapping {
    /// The classes of [`Context::class`].
    const CLASSES: u32 = 6;

    /// A mapping that allows nothing.
    pub const NONE: Self = Self {
        delta: 0,
        allowed: 0,
    };

    /// The mapping of virtual page `vpn` by the valid leaf `pte`, found at
    /// `level`.
    #[must_use]
    pub fn new(pte: Pte, level: u32, vpn: i64) -> Self {
        let low_trits = INDEX_TRITS * level;
        let (_, ppn_low) = split(pte.ppn().into(), low_trits);
        let (_, vpn_low) = split(vpn.into(), low_trits);
        let mut allowed = 0;
        // An entry with `A` = 0 and a misaligned superpage allow nothing.
        if pte.has(flag::A) && ppn_low == 0 {
            let (read, execute) = (pte.has(flag::R), pte.has(flag::X));
            let store = pte.has(flag::W) && pte.has(flag::D);
            let user_page = pte.has(flag::U);
            for class in 0..Self::CLASSES {
                let (user, sum, mxr) = Context::of_class(class);
                let fetch_ok = user == user_page;
                let data_ok = fetch_ok || (!user && sum);
                let load = read || (mxr && execute);
                let kinds = u32::from(execute && fetch_ok)
                    | u32::from(load && data_ok) << 1
                    | u32::from(store && data_ok) << 2;
                allowed |= kinds << (3 * class);
            }
        }
        Self {
            delta: (pte.ppn() + vpn_low as i64 - vpn) * PAGE_SIZE,
            allowed,
        }
    }

    /// The physical address of `va`, in the page this mapping was made for,
    /// whatever accesses it allows: for a debugger.
    #[must_use]
    pub fn physical(self, va: Word) -> Option<Word> {
        Word::new((va.value() + self.delta).into())
    }

    /// The physical address of `va`, in the page this mapping was made for,
    /// or `None` if `ctx` does not allow an access of `kind`.
    #[must_use]
    #[inline]
    pub fn address(self, ctx: &Context, va: Word, kind: AccessKind) -> Option<Word> {
        let kind = match kind {
            AccessKind::Fetch => 0,
            AccessKind::Load => 1,
            AccessKind::Store => 2,
        };
        if self.allowed >> (3 * ctx.class() + kind) & 1 == 0 {
            return None;
        }
        Word::new((va.value() + self.delta).into())
    }
}

/// Walks the tables for virtual address `va` (spec §8.6) and returns the
/// leaf entry and its level, without checking permissions: the part of a
/// translation that an implementation may keep a copy of (spec §8.10).
/// `read` reads one entry at a physical address, or `None` if no memory is
/// behind it.
///
/// # Errors
///
/// Returns [`Fault::Page`] for an invalid address or entry, or a pointer at
/// level 0, and [`Fault::Access`] if an entry cannot be read.
pub fn walk(
    root: i64,
    va: Word,
    mut read: impl FnMut(Word) -> Option<Word>,
) -> Result<(Pte, u32), Fault> {
    if !is_valid(va) {
        return Err(Fault::Page);
    }
    let vpn = page(va);
    let mut table = root;
    for level in (0..LEVELS).rev() {
        let pte = Pte(read(entry_address(table, index(vpn, level))).ok_or(Fault::Access)?);
        if !pte.is_valid() {
            return Err(Fault::Page);
        }
        if pte.is_pointer() {
            table = pte.ppn();
            continue;
        }
        return Ok((pte, level));
    }
    Err(Fault::Page)
}

/// Checks an access of `kind` at `va` against the leaf `pte` found at
/// `level` (spec §8.6, §8.7) and returns the physical address.
///
/// # Errors
///
/// Returns [`Fault::Page`] if the access is not allowed.
pub fn leaf(
    ctx: &Context,
    pte: Pte,
    level: u32,
    va: Word,
    kind: AccessKind,
) -> Result<Word, Fault> {
    let vpn = page(va);
    let low_trits = INDEX_TRITS * level;
    let (_, ppn_low) = split(pte.ppn().into(), low_trits);
    let misaligned = ppn_low != 0;
    let needs_dirty = kind == AccessKind::Store && !pte.has(flag::D);
    if !ctx.allows(pte, kind) || misaligned || !pte.has(flag::A) || needs_dirty {
        return Err(Fault::Page);
    }
    let (_, vpn_low) = split(vpn.into(), low_trits);
    let ppn = i128::from(pte.ppn()) + vpn_low;
    let pa = ppn * i128::from(PAGE_SIZE) + i128::from(offset(va));
    Ok(Word::new(pa).expect("an 18-trit page number gives a word address"))
}

/// Translates virtual address `va` for an access of `kind` in the context
/// `ctx` (spec §8.6): [`walk`], then [`leaf`].
///
/// # Errors
///
/// Returns the fault of the access.
pub fn translate(
    ctx: &Context,
    va: Word,
    kind: AccessKind,
    read: impl FnMut(Word) -> Option<Word>,
) -> Result<Word, Fault> {
    let Some(root) = ctx.root else {
        return Ok(va);
    };
    let (pte, level) = walk(root, va, read)?;
    leaf(ctx, pte, level, va, kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn w(v: i128) -> Word {
        Word::new(v).unwrap()
    }

    #[test]
    fn page_is_the_floor_for_every_word() {
        for v in [0_i128, 1, 2186, 2187, -1, -2187, -2188]
            .into_iter()
            .flat_map(|v| {
                [
                    v,
                    i128::from(Word::MAX) - v.abs(),
                    v.abs() - i128::from(Word::MAX),
                ]
            })
        {
            let a = w(v);
            assert_eq!(page(a), a.value().div_euclid(PAGE_SIZE), "{v}");
            assert_eq!(page(a) * PAGE_SIZE + offset(a), a.value());
        }
    }

    #[test]
    fn pages_use_euclidean_offsets() {
        // Spec §8.2: −1 is in page −1 at offset 2 186; 0h1000 starts page 9.
        assert_eq!((page(w(-1)), offset(w(-1))), (-1, 2186));
        assert_eq!((page(w(19683)), offset(w(19683))), (9, 0));
        // An aligned word never crosses: 2 184 … 2 186 stay in page 0.
        assert_eq!(page(w(2186)), 0);
    }

    #[test]
    fn valid_addresses_have_an_18_trit_page_number() {
        // Spec §8.3: −423 644 303 628 … 423 644 305 814.
        assert!(is_valid(w(-423_644_303_628)));
        assert!(!is_valid(w(-423_644_303_629)));
        assert!(is_valid(w(423_644_305_814)));
        assert!(!is_valid(w(423_644_305_815)));
    }

    /// A [`Mapping`] answers as [`leaf`] does for every valid leaf, level
    /// and context.
    #[test]
    fn mappings_agree_with_leaves() {
        use flag::{A, D, G, R, U, V, W, X};
        let kinds = [AccessKind::Fetch, AccessKind::Load, AccessKind::Store];
        let mut leaves = 0;
        for bits in 0..128_u32 {
            let mut flags = vec![V];
            flags.extend(
                [R, W, X, U, G, A, D]
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| bits >> i & 1 == 1)
                    .map(|(_, f)| f),
            );
            // Page 3¹² is aligned at every level, 729 at two, 5 at one.
            for ppn in [-531_441, 729, 5] {
                let pte = Pte::new(ppn, &flags);
                if !pte.is_valid() || pte.is_pointer() {
                    continue;
                }
                leaves += 1;
                for level in 0..LEVELS {
                    for va in [w(1_000_000), w(-1), w(-123_456_789)] {
                        let mapping = Mapping::new(pte, level, page(va));
                        for mode in [Mode::User, Mode::Supervisor] {
                            for (sum, mxr) in
                                [(false, false), (false, true), (true, false), (true, true)]
                            {
                                let ctx = Context {
                                    root: Some(0),
                                    mode,
                                    sum,
                                    mxr,
                                };
                                for kind in kinds {
                                    assert_eq!(
                                        mapping.address(&ctx, va, kind),
                                        leaf(&ctx, pte, level, va, kind).ok(),
                                        "{flags:?} {ppn} {level} {va} {ctx:?} {kind:?}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(leaves > 100);
    }

    #[test]
    fn indices_are_balanced() {
        // Spec §8.3: page 457 gives indices 0, 1, −272.
        assert_eq!(page(w(1_000_000)), 457);
        assert_eq!(offset(w(1_000_000)), 541);
        assert_eq!([index(457, 2), index(457, 1), index(457, 0)], [0, 1, -272]);
        // Index −364 is the first word of the table, 364 the last.
        assert_eq!(entry_address(10, -364), w(21870));
        assert_eq!(entry_address(10, 364), w(21870 + 2184));
    }

    /// The tables of the example in spec §8.6.
    fn example() -> HashMap<i64, Word> {
        use flag::{A, D, R, U, V, W};
        HashMap::from([
            (22962, Pte::new(11, &[V]).0),
            (25152, Pte::new(12, &[V]).0),
            (26520, Pte::new(13, &[V, R, W, U, A, D]).0),
        ])
    }

    fn read(memory: &HashMap<i64, Word>) -> impl FnMut(Word) -> Option<Word> + '_ {
        // Every word of pages 10 … 13 is backed; unset words are 0.
        |a| {
            (21870..30618)
                .contains(&a.value())
                .then(|| memory.get(&a.value()).copied().unwrap_or(Word::ZERO))
        }
    }

    fn user(satp: i128) -> Context {
        Context::new(Mode::User, w(satp), false, false)
    }

    #[test]
    fn the_worked_example_of_the_spec() {
        let memory = example();
        // The entries as the spec prints them.
        assert_eq!(memory[&22962], w(216_514));
        assert_eq!(memory[&25152], w(236_197));
        assert_eq!(memory[&26520], w(258_889));
        // satp = 0h90000000A (= 2541865828339): MODE 1, PPN 10.
        let ctx = user(2_541_865_828_339);
        assert_eq!(ctx.root, Some(10));
        let pa = translate(&ctx, w(1_000_000), AccessKind::Load, read(&memory));
        assert_eq!(pa, Ok(w(28_972)));
        // The page is not executable.
        let fetch = translate(&ctx, w(1_000_000), AccessKind::Fetch, read(&memory));
        assert_eq!(fetch, Err(Fault::Page));
    }

    #[test]
    fn machine_mode_and_mode_zero_do_not_translate() {
        let m = Context::new(Mode::Machine, w(2_541_865_828_339), false, false);
        assert_eq!(m.root, None);
        let bare = user(10);
        assert_eq!(
            translate(&bare, w(5), AccessKind::Store, |_| None),
            Ok(w(5))
        );
    }

    /// Translates 1 000 000 for `kind` in `ctx`, with the leaf of the
    /// example given `flags`.
    fn with_leaf(flags: &[u32], kind: AccessKind, ctx: &Context) -> Result<Word, Fault> {
        let mut memory = example();
        memory.insert(26520, Pte::new(13, flags).0);
        translate(ctx, w(1_000_000), kind, read(&memory))
    }

    #[test]
    fn permissions_and_flags() {
        use flag::{A, D, R, U, V, W, X};
        let satp = w(2_541_865_828_339);
        let u = Context::new(Mode::User, satp, false, false);
        let s = Context::new(Mode::Supervisor, satp, false, false);
        let s_sum = Context::new(Mode::Supervisor, satp, true, false);
        let u_mxr = Context::new(Mode::User, satp, false, true);
        let (fetch, load, store) = (AccessKind::Fetch, AccessKind::Load, AccessKind::Store);
        let page = Err(Fault::Page);
        // Without A every access faults; without D only a store does.
        assert_eq!(with_leaf(&[V, R, W, U, D], load, &u), page);
        assert!(with_leaf(&[V, R, W, U, A], load, &u).is_ok());
        assert_eq!(with_leaf(&[V, R, W, U, A], store, &u), page);
        // U needs U = 1.
        assert_eq!(with_leaf(&[V, R, W, A, D], load, &u), page);
        // S touches a U page only with SUM, and never fetches from it.
        let all = [V, R, W, X, U, A, D];
        assert_eq!(with_leaf(&all, load, &s), page);
        assert!(with_leaf(&all, store, &s_sum).is_ok());
        assert_eq!(with_leaf(&all, fetch, &s_sum), page);
        assert!(with_leaf(&[V, X, A], fetch, &s).is_ok());
        // MXR lets a load read an execute-only page.
        assert_eq!(with_leaf(&[V, X, U, A], load, &u), page);
        assert!(with_leaf(&[V, X, U, A], load, &u_mxr).is_ok());
        // W without R is invalid.
        assert_eq!(with_leaf(&[V, W, U, A, D], store, &u), page);
    }

    #[test]
    fn invalid_entries() {
        use flag::{A, R, V};
        // A T in a flag, or a non-zero reserved trit.
        let t_flag = Pte(w(i128::from(Pte::new(13, &[V, R, A]).0.value()) - 27));
        assert_eq!(t_flag.0.trit(flag::X), Trit::Neg);
        assert!(!t_flag.is_valid());
        assert!(!Pte::new(13, &[V, R, A, flag::RESERVED]).is_valid());
        // A pointer with A set.
        assert!(!Pte::new(13, &[V, A]).is_valid());
        assert!(Pte::new(13, &[V]).is_valid());
    }

    #[test]
    fn walk_faults() {
        let memory = example();
        let ctx = user(2_541_865_828_339);
        // An address whose page number does not fit 18 trits.
        let far = translate(&ctx, w(423_644_305_815), AccessKind::Load, read(&memory));
        assert_eq!(far, Err(Fault::Page));
        // A root table in a page with nothing behind it.
        let lost = user(2_541_865_828_329 + 100);
        assert_eq!(
            translate(&lost, w(1_000_000), AccessKind::Load, read(&memory)),
            Err(Fault::Access)
        );
        // An unmapped page: the root entry for index 1 is 0.
        let unmapped = translate(&ctx, w(3_i128.pow(19)), AccessKind::Load, read(&memory));
        assert_eq!(unmapped, Err(Fault::Page));
    }

    #[test]
    fn superpages() {
        use flag::{A, R, U, V};
        // A level-1 leaf for PPN 729 maps 3¹³ trytes; VPN[0] picks the page.
        let mut memory = HashMap::new();
        memory.insert(22962, Pte::new(11, &[V]).0);
        memory.insert(25152, Pte::new(729, &[V, R, U, A]).0);
        let ctx = user(2_541_865_828_339);
        let pa = translate(&ctx, w(1_000_000), AccessKind::Load, read(&memory));
        // Page 457 = 729 − 272, so the leaf maps it to 729 − 272 = 457: the
        // superpage happens to be mapped to itself.
        assert_eq!(pa, Ok(w(457 * 2187 + 541)));
        // A misaligned superpage faults.
        memory.insert(25152, Pte::new(730, &[V, R, U, A]).0);
        let pa = translate(&ctx, w(1_000_000), AccessKind::Load, read(&memory));
        assert_eq!(pa, Err(Fault::Page));
    }
}
