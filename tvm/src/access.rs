//! Multi-tryte memory accesses with the checks and fault order of the
//! specification (spec §8.9):
//!
//! 1. alignment, for word accesses (spec §3.3);
//! 2. translation of every tryte, when addresses are translated (spec §8.6);
//! 3. access faults, for every tryte, before anything is written (spec §5.7);
//! 4. octet values, for octet loads (spec §6.10).
//!
//! Because every check happens before the first write, a faulting access has
//! no architectural effect, as spec §5.10 requires. Every address in a fault
//! is the virtual one.

use core::cell::Cell;

use tisa::instruction::Access;
use tisa::paging::{self, AccessKind, Context, Fault, Mapping, PAGE_SIZE};
use tisa::semantics::wrap_binary;
use tisa::{Tryte, Word};

use crate::bus::{Bus, Ram, Unbacked};
use crate::trap::Cause;

/// The largest value an octet may hold.
const OCTET_MAX: i16 = 255;

/// The exception for a translation `fault` of an access of `kind` at `va`.
const fn translation_fault(fault: Fault, kind: AccessKind, addr: Word) -> Cause {
    match (fault, kind) {
        (Fault::Page, AccessKind::Fetch) => Cause::InstructionPageFault { addr },
        (Fault::Page, AccessKind::Load) => Cause::LoadPageFault { addr },
        (Fault::Page, AccessKind::Store) => Cause::StorePageFault { addr },
        (Fault::Access, kind) => access_fault(kind, addr),
    }
}

/// The access fault of an access of `kind` at virtual address `addr`.
const fn access_fault(kind: AccessKind, addr: Word) -> Cause {
    match kind {
        AccessKind::Fetch => Cause::InstructionAccessFault { addr },
        AccessKind::Load => Cause::LoadAccessFault { addr },
        AccessKind::Store => Cause::StoreAccessFault { addr },
    }
}

/// Translates virtual address `va` for an access of `kind` (spec §8.6),
/// reading page-table entries from `bus`.
///
/// # Errors
///
/// Returns the page fault or access fault of the access.
#[allow(clippy::inline_always)] // the hot path of every block: measured
#[inline(always)]
pub fn translate(bus: &impl Bus, ctx: &Mmu<'_>, va: Word, kind: AccessKind) -> Result<Word, Cause> {
    let Some(root) = ctx.ctx.root else {
        return Ok(va);
    };
    let mapping = match ctx.tlb.and_then(|t| t.lookup(root, paging::page(va))) {
        Some(mapping) => mapping,
        None => walk(bus, ctx, root, va, kind)?,
    };
    mapping
        .address(&ctx.ctx, va, kind)
        .ok_or_else(|| translation_fault(Fault::Page, kind, va))
}

/// Finds the leaf for `va` in the tables, and keeps a copy in the TLB.
#[cold]
fn walk(
    bus: &impl Bus,
    ctx: &Mmu<'_>,
    root: i64,
    va: Word,
    kind: AccessKind,
) -> Result<Mapping, Cause> {
    let (pte, level) = paging::walk(root, va, |pa| bus.read_trytes(pa).ok())
        .map_err(|fault| translation_fault(fault, kind, va))?;
    let vpn = paging::page(va);
    let mapping = Mapping::new(pte, level, vpn);
    if let Some(tlb) = ctx.tlb {
        tlb.insert(root, vpn, mapping);
    }
    Ok(mapping)
}

/// What a translation needs: the context of spec §8.6 and, optionally, a
/// TLB that keeps copies of leaf entries (spec §8.10).
#[derive(Clone, Copy, Debug)]
pub struct Mmu<'a> {
    /// Mode, root table, `SUM` and `MXR`.
    pub ctx: Context,
    /// Copies of translations, or `None` to walk the tables every time.
    pub tlb: Option<&'a Tlb>,
}

impl Mmu<'_> {
    /// No translation and no TLB.
    pub const BARE: Self = Self {
        ctx: Context::BARE,
        tlb: None,
    };
}

/// The number of entries of a [`Tlb`].
const TLB_ENTRIES: usize = 512;

/// A TLB: copies of the leaf entries that translations found, keyed by the
/// root table and the virtual page (spec §8.10). Keying by the root keeps
/// address spaces apart, but a change to an entry is seen only after
/// [`Tlb::flush`], which `SFENCE.VMA` calls. Permissions are checked on each
/// access, from the copy. Two TLBs always compare equal: a TLB changes
/// only how fast a hart runs, never what it does when software follows
/// §8.10.
#[derive(Clone)]
pub struct Tlb(Vec<Cell<TlbEntry>>);

/// A copy in a [`Tlb`]: the root table's page, the virtual page, and the
/// leaf found for it.
#[derive(Clone, Copy)]
struct TlbEntry {
    root: i64,
    vpn: i64,
    mapping: Mapping,
}

impl TlbEntry {
    const EMPTY: Self = Self {
        root: 0,
        // No address is in this page.
        vpn: i64::MIN,
        mapping: Mapping::NONE,
    };
}

impl Tlb {
    /// An empty TLB.
    #[must_use]
    pub fn new() -> Self {
        Self(vec![Cell::new(TlbEntry::EMPTY); TLB_ENTRIES])
    }

    #[inline]
    fn slot(&self, vpn: i64) -> &Cell<TlbEntry> {
        &self.0[vpn.rem_euclid(TLB_ENTRIES as i64) as usize]
    }

    #[allow(clippy::inline_always)]
    #[inline(always)]
    fn lookup(&self, root: i64, vpn: i64) -> Option<Mapping> {
        let entry = self.slot(vpn).get();
        if entry.vpn == vpn && entry.root == root {
            Some(entry.mapping)
        } else {
            None
        }
    }

    fn insert(&self, root: i64, vpn: i64, mapping: Mapping) {
        self.slot(vpn).set(TlbEntry { root, vpn, mapping });
    }

    /// Forgets every copy.
    pub fn flush(&self) {
        for entry in &self.0 {
            entry.set(TlbEntry::EMPTY);
        }
    }
}

impl Default for Tlb {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for Tlb {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Tlb {}

impl core::fmt::Debug for Tlb {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Tlb")
    }
}

/// Where the trytes of an access are in memory. Consecutive trytes of one
/// page are consecutive in memory, and an access is at most 4 trytes, so it
/// is one run, or two if it crosses into another page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// The physical address of the first tryte.
    first: Word,
    /// The number of trytes that follow on from `first`.
    run: u8,
    /// The physical address of the tryte after those.
    second: Word,
    /// The number of trytes.
    count: u8,
}

impl Span {
    /// The word at physical address `pa`.
    pub(crate) const fn word(pa: Word) -> Self {
        Self::one(pa, 3)
    }

    /// `count` consecutive trytes from `first`.
    #[inline]
    const fn one(first: Word, count: u8) -> Self {
        Self {
            first,
            run: count,
            second: first,
            count,
        }
    }

    /// The physical address of tryte `i`.
    #[inline]
    const fn at(&self, i: u8) -> Word {
        if i < self.run {
            self.first.wrapping_add(i as i64)
        } else {
            self.second.wrapping_add((i - self.run) as i64)
        }
    }

    /// The physical addresses, in the order of the virtual ones.
    pub fn addresses(self) -> impl Iterator<Item = Word> {
        (0..self.count).map(move |i| self.at(i))
    }

    /// The first tryte that `missing` holds for, as a virtual address, if
    /// the span starts at virtual address `ea`.
    fn find(&self, ea: Word, missing: impl Fn(Word) -> bool) -> Option<Word> {
        (0..self.count)
            .find(|&i| missing(self.at(i)))
            .map(|i| ea.wrapping_add(i.into()))
    }
}

/// Translates the `count` trytes from `ea`, in address order.
#[inline]
fn span(
    bus: &impl Bus,
    ctx: &Mmu<'_>,
    ea: Word,
    count: u8,
    kind: AccessKind,
) -> Result<Span, Cause> {
    let first = translate(bus, ctx, ea, kind)?;
    let left = PAGE_SIZE - paging::offset(ea);
    if ctx.ctx.root.is_none() || i64::from(count) <= left {
        return Ok(Span::one(first, count));
    }
    // Fewer than `count` ≤ 4 trytes are left in the page.
    let second = translate(bus, ctx, ea.wrapping_add(left), kind)?;
    Ok(Span {
        first,
        run: left as u8,
        second,
        count,
    })
}

/// Fetches the instruction word at `pc`.
///
/// # Errors
///
/// Returns the *instruction-page-fault* or *instruction-access-fault*.
#[inline]
pub fn fetch(bus: &impl Bus, ctx: &Mmu<'_>, pc: Word) -> Result<Word, Cause> {
    // `pc` is a multiple of 3 and a page holds 2187 trytes, so the word lies
    // in one page: one translation serves its three trytes.
    debug_assert!(pc.is_aligned());
    let p = translate(bus, ctx, pc, AccessKind::Fetch)?;
    bus.read_trytes(p).map_err(|Unbacked(a)| {
        access_fault(
            AccessKind::Fetch,
            pc.wrapping_add(a.value().wrapping_sub(p.value())),
        )
    })
}

/// The misalignment exception of a word access of `kind` at `ea`.
const fn misaligned(kind: AccessKind, ea: Word) -> Cause {
    match kind {
        AccessKind::Store => Cause::StoreAddressMisaligned { addr: ea },
        _ => Cause::LoadAddressMisaligned { addr: ea },
    }
}

/// The access fault of the word at `pa`, which is not backed as a word: it
/// names the first tryte with nothing behind it, or the word itself if each
/// tryte is backed but not as a word.
#[cold]
fn word_fault(bus: &impl Bus, ea: Word, pa: Word, kind: AccessKind) -> Cause {
    let missing = Span::one(pa, 3).find(ea, |p| !bus.is_backed(p));
    access_fault(kind, missing.unwrap_or(ea))
}

/// Checks a word access at virtual address `ea` as `LW` (for a load) or
/// `SW` (for a store) would, and returns its physical address: what `LR.W`
/// and `SC.W` need (spec §8.11).
///
/// # Errors
///
/// Returns the exception the access raises.
pub fn check_word(
    bus: &impl Bus,
    ctx: &Mmu<'_>,
    ea: Word,
    kind: AccessKind,
) -> Result<Word, Cause> {
    if !ea.is_aligned() {
        return Err(misaligned(kind, ea));
    }
    let pa = translate(bus, ctx, ea, kind)?;
    if !bus.is_word_backed(pa) {
        return Err(word_fault(bus, ea, pa, kind));
    }
    Ok(pa)
}

/// Reads the word at physical address `pa`, which [`check_word`] has checked.
///
/// # Panics
///
/// Panics if the word is not backed.
#[must_use]
pub fn read_checked(bus: &impl Bus, pa: Word) -> Word {
    bus.read_word(pa).expect("checked by check_word")
}

/// Writes the word at physical address `pa`, which [`check_word`] has checked.
///
/// # Panics
///
/// Panics if the word is not backed.
pub fn write_checked(bus: &mut impl Bus, pa: Word, value: Word) {
    bus.write_word(pa, value).expect("checked by check_word");
}

/// Checks an access to the `F54` at virtual address `ea`, as [`check_word`] does,
/// and returns the physical addresses of its words, which can lie on two pages.
///
/// # Errors
///
/// Returns the exception the access raises.
pub fn check_double(
    bus: &impl Bus,
    ctx: &Mmu<'_>,
    ea: Word,
    kind: AccessKind,
) -> Result<[Word; 2], Cause> {
    if !ea.is_aligned() {
        return Err(misaligned(kind, ea));
    }
    let above = ea.wrapping_add(3);
    // Both translations come before any access fault (spec §8.9).
    let low = translate(bus, ctx, ea, kind)?;
    let high = translate(bus, ctx, above, kind)?;
    for (va, pa) in [(ea, low), (above, high)] {
        if !bus.is_word_backed(pa) {
            return Err(word_fault(bus, va, pa, kind));
        }
    }
    Ok([low, high])
}

/// Performs a load of kind `access` at effective address `ea`.
///
/// # Errors
///
/// Returns the exception the load raises.
#[allow(clippy::inline_always)] // the hot path of every block: measured
#[inline(always)]
pub fn load(bus: &impl Bus, ctx: &Mmu<'_>, access: Access, ea: Word) -> Result<Word, Cause> {
    let kind = AccessKind::Load;
    match access {
        Access::Tryte => {
            let pa = translate(bus, ctx, ea, kind)?;
            match bus.read(pa) {
                Ok(t) => Ok(t.into()),
                Err(_) => Err(access_fault(kind, ea)),
            }
        }
        Access::Word => {
            if !ea.is_aligned() {
                return Err(misaligned(kind, ea));
            }
            let pa = translate(bus, ctx, ea, kind)?;
            match bus.read_word(pa) {
                Ok(word) => Ok(word),
                Err(_) => Err(word_fault(bus, ea, pa, kind)),
            }
        }
        Access::Octets { count, signed } => {
            let span = span(bus, ctx, ea, count, kind)?;
            let mut trytes = [Tryte::ZERO; 4];
            for i in 0..count {
                trytes[usize::from(i)] = bus
                    .read(span.at(i))
                    .map_err(|_| access_fault(kind, ea.wrapping_add(i.into())))?;
            }
            let mut value = 0;
            for i in (0..count).rev() {
                let t = trytes[usize::from(i)];
                if !(0..=OCTET_MAX).contains(&t.value()) {
                    return Err(invalid_octet(ea, &trytes[..count.into()]));
                }
                value = value * 256 + i64::from(t);
            }
            let mut value = i128::from(value);
            if signed {
                let width = tisa::instruction::Width::signed(8 * count).expect("1, 2 or 4 octets");
                value = wrap_binary(value, width);
            }
            Ok(Word::new(value).expect("a 32-bit value fits a word"))
        }
    }
}

/// The exception of an octet load at `ea` that read `trytes`.
#[cold]
fn invalid_octet(ea: Word, trytes: &[Tryte]) -> Cause {
    // The most significant of the trytes that are not octets.
    let i = trytes
        .iter()
        .rposition(|t| !(0..=OCTET_MAX).contains(&t.value()))
        .expect("the caller found one");
    Cause::InvalidOctet {
        addr: ea.wrapping_add(i as i64),
        value: trytes[i],
    }
}

/// Performs a store of kind `access` of `value` at effective address `ea`,
/// and returns where it wrote.
///
/// # Errors
///
/// Returns the exception the store raises; then nothing has been written.
#[allow(clippy::inline_always)] // the hot path of every block: measured
#[inline(always)]
pub fn store(
    bus: &mut impl Bus,
    ctx: &Mmu<'_>,
    access: Access,
    ea: Word,
    value: Word,
) -> Result<Span, Cause> {
    let kind = AccessKind::Store;
    match access {
        Access::Tryte => {
            let pa = translate(bus, ctx, ea, kind)?;
            // ST keeps trits t0–t8: wrap₉ of the value.
            match bus.write(pa, Tryte::wrapping(value.into())) {
                Ok(()) => Ok(Span::one(pa, 1)),
                Err(_) => Err(access_fault(kind, ea)),
            }
        }
        Access::Word => {
            if !ea.is_aligned() {
                return Err(misaligned(kind, ea));
            }
            let pa = translate(bus, ctx, ea, kind)?;
            match bus.write_word(pa, value) {
                Ok(()) => Ok(Span::one(pa, 3)),
                Err(_) => Err(word_fault(bus, ea, pa, kind)),
            }
        }
        Access::Octets { count, .. } => {
            let span = span(bus, ctx, ea, count, kind)?;
            if let Some(v) = span.find(ea, |p| !bus.is_backed(p)) {
                return Err(Cause::StoreAccessFault { addr: v });
            }
            for i in 0..count {
                // The value modulo 256ⁿ, one octet a tryte, least significant
                // first: the octets of its two's complement.
                let octet = value.value() >> (8 * i) & 0xFF;
                let octet = Tryte::new(octet.into()).expect("an octet fits a tryte");
                bus.write(span.at(i), octet).expect("checked above");
            }
            Ok(span)
        }
    }
}

/// [`load`], not inlined: for the loads a block does not specialize.
///
/// # Errors
///
/// As [`load`].
#[inline(never)]
pub fn load_any(ram: &Ram, ctx: &Mmu<'_>, access: Access, ea: Word) -> Result<Word, Cause> {
    load(ram, ctx, access, ea)
}

/// [`store`], not inlined: for the stores a block does not specialize.
///
/// # Errors
///
/// As [`store`].
#[inline(never)]
pub fn store_any(
    ram: &mut Ram,
    ctx: &Mmu<'_>,
    access: Access,
    ea: Word,
    value: Word,
) -> Result<Span, Cause> {
    store(ram, ctx, access, ea, value)
}

/// Writes `trytes` at consecutive physical addresses from `start`, or
/// nothing if any address is unbacked.
///
/// # Errors
///
/// Returns the first unbacked address.
pub fn write_all(bus: &mut impl Bus, start: Word, trytes: &[Tryte]) -> Result<(), Unbacked> {
    let addrs = (0..trytes.len()).map(|i| start.wrapping_add(i as i64));
    if let Some(addr) = addrs.clone().find(|&a| !bus.is_backed(a)) {
        return Err(Unbacked(addr));
    }
    for (addr, &t) in addrs.zip(trytes) {
        bus.write(addr, t)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: i64 = 19683;

    fn w(v: i64) -> Word {
        Word::new(v.into()).unwrap()
    }

    fn ram() -> Ram {
        Ram::new(w(BASE), 9)
    }

    fn octets(count: u8, signed: bool) -> Access {
        Access::Octets { count, signed }
    }

    #[test]
    fn word_round_trip_is_little_endian() {
        let mut ram = ram();
        store(&mut ram, &Mmu::BARE, Access::Word, w(BASE), w(25)).unwrap();
        // 25 = 0h1Y fits the first tryte.
        assert_eq!(ram.as_slice()[0], Tryte::new(25).unwrap());
        assert_eq!(load(&ram, &Mmu::BARE, Access::Word, w(BASE)), Ok(w(25)));
    }

    #[test]
    fn alignment_is_checked_before_access() {
        let mut ram = ram();
        assert_eq!(
            load(&ram, &Mmu::BARE, Access::Word, w(1)),
            Err(Cause::LoadAddressMisaligned { addr: w(1) })
        );
        assert_eq!(
            store(&mut ram, &Mmu::BARE, Access::Word, w(BASE + 1), w(0)),
            Err(Cause::StoreAddressMisaligned { addr: w(BASE + 1) })
        );
        assert_eq!(
            load(&ram, &Mmu::BARE, Access::Word, w(0)),
            Err(Cause::LoadAccessFault { addr: w(0) })
        );
    }

    #[test]
    fn partial_stores_never_happen() {
        let mut ram = ram();
        // An SO32 at the last 2 trytes of RAM faults on the third tryte and writes nothing.
        let ea = w(BASE + 7);
        assert_eq!(
            store(&mut ram, &Mmu::BARE, octets(4, false), ea, w(0x0101_0101)),
            Err(Cause::StoreAccessFault { addr: w(BASE + 9) })
        );
        assert!(ram.as_slice().iter().all(|&t| t == Tryte::ZERO));
    }

    #[test]
    fn octet_example_of_spec() {
        // Trytes 44, 41, 12, 228 hold 3 826 002 220 (spec §6.9).
        let mut ram = ram();
        let trytes = [44, 41, 12, 228].map(|v| Tryte::new(v).unwrap());
        write_all(&mut ram, w(BASE), &trytes).unwrap();
        assert_eq!(
            load(&ram, &Mmu::BARE, octets(4, false), w(BASE)),
            Ok(w(3_826_002_220))
        );
        assert_eq!(
            load(&ram, &Mmu::BARE, octets(4, true), w(BASE)),
            Ok(w(-468_965_076))
        );
        // Storing the signed value gives the same octets.
        store(
            &mut ram,
            &Mmu::BARE,
            octets(4, false),
            w(BASE + 4),
            w(-468_965_076),
        )
        .unwrap();
        assert_eq!(&ram.as_slice()[4..8], &trytes);
    }

    #[test]
    fn octet_loads_check_access_before_values() {
        let mut ram = ram();
        ram.write(w(BASE + 8), Tryte::new(-1).unwrap()).unwrap();
        // The tryte at BASE + 8 is not an octet, but BASE + 9 is unbacked: access first.
        assert_eq!(
            load(&ram, &Mmu::BARE, octets(2, false), w(BASE + 8)),
            Err(Cause::LoadAccessFault { addr: w(BASE + 9) })
        );
        assert_eq!(
            load(&ram, &Mmu::BARE, octets(1, false), w(BASE + 8)),
            Err(Cause::InvalidOctet {
                addr: w(BASE + 8),
                value: Tryte::new(-1).unwrap()
            })
        );
    }

    #[test]
    fn tryte_store_keeps_low_trits() {
        let mut ram = ram();
        // 9842 = 3⁹ − 9841 wraps to −9841.
        store(&mut ram, &Mmu::BARE, Access::Tryte, w(BASE), w(9842)).unwrap();
        assert_eq!(load(&ram, &Mmu::BARE, Access::Tryte, w(BASE)), Ok(w(-9841)));
    }
}
