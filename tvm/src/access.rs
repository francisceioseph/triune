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

use tisa::instruction::Access;
use tisa::paging::{self, AccessKind, Context, Fault};
use tisa::semantics::wrap_binary;
use tisa::{Tryte, Word};

use crate::bus::{Bus, Unbacked};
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
pub fn translate(bus: &impl Bus, ctx: &Context, va: Word, kind: AccessKind) -> Result<Word, Cause> {
    paging::translate(ctx, va, kind, |pa| read_trytes(bus, pa).ok())
        .map_err(|fault| translation_fault(fault, kind, va))
}

/// The virtual and physical addresses of the `count` trytes from `va`, in
/// address order. Consecutive trytes of one page are consecutive in memory,
/// so each page is translated once.
fn translate_all(
    bus: &impl Bus,
    ctx: &Context,
    va: Word,
    count: usize,
    kind: AccessKind,
) -> Result<Vec<(Word, Word)>, Cause> {
    let mut out: Vec<(Word, Word)> = Vec::with_capacity(count);
    for i in 0..count {
        let v = va.wrapping_add(i as i64);
        let p = match out.last() {
            Some(&(prev_v, prev_p))
                if ctx.root.is_none() || paging::page(prev_v) == paging::page(v) =>
            {
                prev_p.wrapping_add(1)
            }
            _ => translate(bus, ctx, v, kind)?,
        };
        out.push((v, p));
    }
    Ok(out)
}

/// Reads the trytes at the physical addresses of `addrs`.
fn read_all(
    bus: &impl Bus,
    addrs: &[(Word, Word)],
    kind: AccessKind,
) -> Result<Vec<(Word, Tryte)>, Cause> {
    addrs
        .iter()
        .map(|&(v, p)| {
            bus.read(p)
                .map(|t| (v, t))
                .map_err(|_| access_fault(kind, v))
        })
        .collect()
}

/// Fetches the instruction word at `pc`.
///
/// # Errors
///
/// Returns the *instruction-page-fault* or *instruction-access-fault*.
pub fn fetch(bus: &impl Bus, ctx: &Context, pc: Word) -> Result<Word, Cause> {
    // `pc` is a multiple of 3 and a page holds 2187 trytes, so the word lies
    // in one page: one translation serves its three trytes.
    debug_assert!(pc.is_aligned());
    let p = translate(bus, ctx, pc, AccessKind::Fetch)?;
    let read = |i: i64| {
        bus.read(p.wrapping_add(i))
            .map_err(|_| access_fault(AccessKind::Fetch, pc.wrapping_add(i)))
    };
    Ok(Word::from_trytes([read(0)?, read(1)?, read(2)?]))
}

/// Reads the word at physical address `addr` tryte by tryte, as a fetch or
/// a page-table read does, so that a device register cannot be read this
/// way (spec §9.8).
fn read_trytes(bus: &impl Bus, addr: Word) -> Result<Word, Unbacked> {
    let t0 = bus.read(addr)?;
    let t1 = bus.read(addr.wrapping_add(1))?;
    let t2 = bus.read(addr.wrapping_add(2))?;
    Ok(Word::from_trytes([t0, t1, t2]))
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
    ctx: &Context,
    ea: Word,
    kind: AccessKind,
) -> Result<Word, Cause> {
    if !ea.is_aligned() {
        return Err(if kind == AccessKind::Store {
            Cause::StoreAddressMisaligned { addr: ea }
        } else {
            Cause::LoadAddressMisaligned { addr: ea }
        });
    }
    let addrs = translate_all(bus, ctx, ea, 3, kind)?;
    let (va, pa) = addrs[0];
    if !bus.is_word_backed(pa) {
        // The first tryte with nothing behind it, or the word itself if
        // each tryte is backed but not as a word.
        let v = addrs
            .iter()
            .find(|&&(_, p)| !bus.is_backed(p))
            .map_or(va, |&(v, _)| v);
        return Err(access_fault(kind, v));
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

/// Performs a load of kind `access` at effective address `ea`.
///
/// # Errors
///
/// Returns the exception the load raises.
pub fn load(bus: &impl Bus, ctx: &Context, access: Access, ea: Word) -> Result<Word, Cause> {
    let kind = AccessKind::Load;
    match access {
        Access::Tryte => {
            let addrs = translate_all(bus, ctx, ea, 1, kind)?;
            Ok(read_all(bus, &addrs, kind)?[0].1.into())
        }
        Access::Word => {
            let pa = check_word(bus, ctx, ea, kind)?;
            Ok(read_checked(bus, pa))
        }
        Access::Octets { count, signed } => {
            let addrs = translate_all(bus, ctx, ea, count.into(), kind)?;
            let trytes = read_all(bus, &addrs, kind)?;
            let mut value: i128 = 0;
            for &(addr, t) in trytes.iter().rev() {
                if !(0..=OCTET_MAX).contains(&t.value()) {
                    return Err(Cause::InvalidOctet { addr, value: t });
                }
                value = value * 256 + i128::from(t);
            }
            if signed {
                let width = tisa::instruction::Width::signed(8 * count).expect("1, 2 or 4 octets");
                value = wrap_binary(value, width);
            }
            Ok(Word::new(value).expect("a 32-bit value fits a word"))
        }
    }
}

/// Performs a store of kind `access` of `value` at effective address `ea`,
/// and returns the physical addresses it wrote.
///
/// # Errors
///
/// Returns the exception the store raises; then nothing has been written.
pub fn store(
    bus: &mut impl Bus,
    ctx: &Context,
    access: Access,
    ea: Word,
    value: Word,
) -> Result<Vec<Word>, Cause> {
    let trytes: Vec<Tryte> = match access {
        // ST keeps trits t0–t8: wrap₉ of the value.
        Access::Tryte => vec![Tryte::wrapping(value.into())],
        Access::Word => {
            let pa = check_word(bus, ctx, ea, AccessKind::Store)?;
            write_checked(bus, pa, value);
            return Ok(vec![pa, pa.wrapping_add(1), pa.wrapping_add(2)]);
        }
        Access::Octets { count, .. } => {
            // The value modulo 256ⁿ, one octet per tryte, least significant first.
            let mut v = i128::from(value).rem_euclid(1_i128 << (8 * count));
            (0..count)
                .map(|_| {
                    let octet = Tryte::new(v % 256).expect("an octet fits a tryte");
                    v /= 256;
                    octet
                })
                .collect()
        }
    };
    let addrs = translate_all(bus, ctx, ea, trytes.len(), AccessKind::Store)?;
    if let Some(&(v, _)) = addrs.iter().find(|&&(_, p)| !bus.is_backed(p)) {
        return Err(Cause::StoreAccessFault { addr: v });
    }
    for (&(_, p), &t) in addrs.iter().zip(&trytes) {
        bus.write(p, t).expect("checked above");
    }
    Ok(addrs.into_iter().map(|(_, p)| p).collect())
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
    use crate::bus::Ram;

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
        store(&mut ram, &Context::BARE, Access::Word, w(BASE), w(25)).unwrap();
        // 25 = 0h1Y fits the first tryte.
        assert_eq!(ram.as_slice()[0], Tryte::new(25).unwrap());
        assert_eq!(load(&ram, &Context::BARE, Access::Word, w(BASE)), Ok(w(25)));
    }

    #[test]
    fn alignment_is_checked_before_access() {
        let mut ram = ram();
        assert_eq!(
            load(&ram, &Context::BARE, Access::Word, w(1)),
            Err(Cause::LoadAddressMisaligned { addr: w(1) })
        );
        assert_eq!(
            store(&mut ram, &Context::BARE, Access::Word, w(BASE + 1), w(0)),
            Err(Cause::StoreAddressMisaligned { addr: w(BASE + 1) })
        );
        assert_eq!(
            load(&ram, &Context::BARE, Access::Word, w(0)),
            Err(Cause::LoadAccessFault { addr: w(0) })
        );
    }

    #[test]
    fn partial_stores_never_happen() {
        let mut ram = ram();
        // An SO32 at the last 2 trytes of RAM faults on the third tryte and writes nothing.
        let ea = w(BASE + 7);
        assert_eq!(
            store(
                &mut ram,
                &Context::BARE,
                octets(4, false),
                ea,
                w(0x0101_0101)
            ),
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
            load(&ram, &Context::BARE, octets(4, false), w(BASE)),
            Ok(w(3_826_002_220))
        );
        assert_eq!(
            load(&ram, &Context::BARE, octets(4, true), w(BASE)),
            Ok(w(-468_965_076))
        );
        // Storing the signed value gives the same octets.
        store(
            &mut ram,
            &Context::BARE,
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
            load(&ram, &Context::BARE, octets(2, false), w(BASE + 8)),
            Err(Cause::LoadAccessFault { addr: w(BASE + 9) })
        );
        assert_eq!(
            load(&ram, &Context::BARE, octets(1, false), w(BASE + 8)),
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
        store(&mut ram, &Context::BARE, Access::Tryte, w(BASE), w(9842)).unwrap();
        assert_eq!(
            load(&ram, &Context::BARE, Access::Tryte, w(BASE)),
            Ok(w(-9841))
        );
    }
}
