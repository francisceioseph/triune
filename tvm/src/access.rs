//! Multi-tryte memory accesses with the checks and fault order of the
//! specification:
//!
//! 1. alignment, for word accesses (spec §3.3);
//! 2. access faults, for every tryte, before anything is written (spec §5.7);
//! 3. octet values, for octet loads (spec §6.10).
//!
//! Because every check happens before the first write, a faulting access has
//! no architectural effect, as spec §5.10 requires.

use tisa::instruction::Access;
use tisa::semantics::wrap_binary;
use tisa::{Tryte, Word};

use crate::bus::{Bus, Unbacked};
use crate::trap::Cause;

/// The largest value an octet may hold.
const OCTET_MAX: i16 = 255;

/// Fetches the instruction word at `pc`.
///
/// # Errors
///
/// Returns the first unbacked address.
pub fn fetch(bus: &impl Bus, pc: Word) -> Result<Word, Unbacked> {
    read_word(bus, pc)
}

fn read_word(bus: &impl Bus, addr: Word) -> Result<Word, Unbacked> {
    let t0 = bus.read(addr)?;
    let t1 = bus.read(addr.wrapping_add(1))?;
    let t2 = bus.read(addr.wrapping_add(2))?;
    Ok(Word::from_trytes([t0, t1, t2]))
}

/// Performs a load of kind `access` at effective address `ea`.
///
/// # Errors
///
/// Returns the exception the load raises.
pub fn load(bus: &impl Bus, access: Access, ea: Word) -> Result<Word, Cause> {
    let fault = |Unbacked(addr)| Cause::LoadAccessFault { addr };
    match access {
        Access::Tryte => bus.read(ea).map(Word::from).map_err(fault),
        Access::Word => {
            if !ea.is_aligned() {
                return Err(Cause::LoadAddressMisaligned { addr: ea });
            }
            read_word(bus, ea).map_err(fault)
        }
        Access::Octets { count, signed } => {
            let trytes = (0..count)
                .map(|i| {
                    let addr = ea.wrapping_add(i.into());
                    bus.read(addr).map(|t| (addr, t))
                })
                .collect::<Result<Vec<_>, _>>()
                .map_err(fault)?;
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

/// Performs a store of kind `access` of `value` at effective address `ea`.
///
/// # Errors
///
/// Returns the exception the store raises; then nothing has been written.
pub fn store(bus: &mut impl Bus, access: Access, ea: Word, value: Word) -> Result<(), Cause> {
    let trytes: Vec<Tryte> = match access {
        // ST keeps trits t0–t8: wrap₉ of the value.
        Access::Tryte => vec![Tryte::wrapping(value.into())],
        Access::Word => {
            if !ea.is_aligned() {
                return Err(Cause::StoreAddressMisaligned { addr: ea });
            }
            value.to_trytes().to_vec()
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
    write_all(bus, ea, &trytes).map_err(|Unbacked(addr)| Cause::StoreAccessFault { addr })
}

/// Writes `trytes` at consecutive addresses from `start`, or nothing if any
/// address is unbacked.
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
        store(&mut ram, Access::Word, w(BASE), w(25)).unwrap();
        // 25 = 0h1Y fits the first tryte.
        assert_eq!(ram.as_slice()[0], Tryte::new(25).unwrap());
        assert_eq!(load(&ram, Access::Word, w(BASE)), Ok(w(25)));
    }

    #[test]
    fn alignment_is_checked_before_access() {
        let mut ram = ram();
        assert_eq!(
            load(&ram, Access::Word, w(1)),
            Err(Cause::LoadAddressMisaligned { addr: w(1) })
        );
        assert_eq!(
            store(&mut ram, Access::Word, w(BASE + 1), w(0)),
            Err(Cause::StoreAddressMisaligned { addr: w(BASE + 1) })
        );
        assert_eq!(
            load(&ram, Access::Word, w(0)),
            Err(Cause::LoadAccessFault { addr: w(0) })
        );
    }

    #[test]
    fn partial_stores_never_happen() {
        let mut ram = ram();
        // An SO32 at the last 2 trytes of RAM faults on the third tryte and writes nothing.
        let ea = w(BASE + 7);
        assert_eq!(
            store(&mut ram, octets(4, false), ea, w(0x0101_0101)),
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
        assert_eq!(load(&ram, octets(4, false), w(BASE)), Ok(w(3_826_002_220)));
        assert_eq!(load(&ram, octets(4, true), w(BASE)), Ok(w(-468_965_076)));
        // Storing the signed value gives the same octets.
        store(&mut ram, octets(4, false), w(BASE + 4), w(-468_965_076)).unwrap();
        assert_eq!(&ram.as_slice()[4..8], &trytes);
    }

    #[test]
    fn octet_loads_check_access_before_values() {
        let mut ram = ram();
        ram.write(w(BASE + 8), Tryte::new(-1).unwrap()).unwrap();
        // The tryte at BASE + 8 is not an octet, but BASE + 9 is unbacked: access first.
        assert_eq!(
            load(&ram, octets(2, false), w(BASE + 8)),
            Err(Cause::LoadAccessFault { addr: w(BASE + 9) })
        );
        assert_eq!(
            load(&ram, octets(1, false), w(BASE + 8)),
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
        store(&mut ram, Access::Tryte, w(BASE), w(9842)).unwrap();
        assert_eq!(load(&ram, Access::Tryte, w(BASE)), Ok(w(-9841)));
    }
}
