//! The memory bus: tryte-addressed storage (spec chapter 3).
//!
//! A [`Bus`] answers single-tryte reads and writes and reports which
//! addresses are backed. Multi-tryte accesses, alignment and fault ordering
//! are built on top of it in [`crate::access`]. Aligned word accesses have
//! their own methods, which memory gets for free and devices override: a
//! device register is a word, not three trytes (spec §9.8).

use tisa::{Tryte, Word};

/// An access to an address with nothing behind it (spec §3.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unbacked(pub Word);

/// Tryte-addressed memory and devices.
pub trait Bus {
    /// Reads the tryte at `addr`.
    ///
    /// # Errors
    ///
    /// Returns [`Unbacked`] if nothing is mapped at `addr`.
    fn read(&self, addr: Word) -> Result<Tryte, Unbacked>;

    /// Writes the tryte at `addr`.
    ///
    /// # Errors
    ///
    /// Returns [`Unbacked`] if nothing is mapped at `addr`; then nothing is written.
    fn write(&mut self, addr: Word, value: Tryte) -> Result<(), Unbacked>;

    /// The RAM behind the bus: the only memory that can hold code.
    fn ram(&self) -> &Ram;

    /// The RAM behind the bus, to change.
    fn ram_mut(&mut self) -> &mut Ram;

    /// Whether `addr` is backed by memory or a device.
    fn is_backed(&self, addr: Word) -> bool {
        self.read(addr).is_ok()
    }

    /// Whether the word at `addr`, a multiple of 3, can be read and written
    /// as a word. By default: whether its three trytes are backed.
    fn is_word_backed(&self, addr: Word) -> bool {
        (0..3).all(|i| self.is_backed(addr.wrapping_add(i)))
    }

    /// Reads the word at `addr`, a multiple of 3. By default as
    /// [`Bus::read_trytes`]; a device gives its register.
    ///
    /// # Errors
    ///
    /// Returns the first address with nothing behind it.
    fn read_word(&self, addr: Word) -> Result<Word, Unbacked> {
        self.read_trytes(addr)
    }

    /// Reads the word at `addr`, a multiple of 3, by its three trytes, as a
    /// fetch or a page-table read does, so that a device register cannot be
    /// read this way (spec §9.8).
    ///
    /// # Errors
    ///
    /// Returns the first address with nothing behind it.
    fn read_trytes(&self, addr: Word) -> Result<Word, Unbacked> {
        let t0 = self.read(addr)?;
        let t1 = self.read(addr.wrapping_add(1))?;
        let t2 = self.read(addr.wrapping_add(2))?;
        Ok(Word::from_trytes([t0, t1, t2]))
    }

    /// Writes the word at `addr`, a multiple of 3, by its three trytes, or
    /// nothing if one of them is not backed.
    ///
    /// # Errors
    ///
    /// Returns the first address with nothing behind it.
    fn write_word(&mut self, addr: Word, value: Word) -> Result<(), Unbacked> {
        if let Some(a) = (0..3)
            .map(|i| addr.wrapping_add(i))
            .find(|&a| !self.is_backed(a))
        {
            return Err(Unbacked(a));
        }
        for (i, t) in value.to_trytes().into_iter().enumerate() {
            self.write(addr.wrapping_add(i as i64), t)?;
        }
        Ok(())
    }
}

/// The first of the three addresses from `addr` with nothing behind it.
#[cold]
fn first_unbacked(bus: &impl Bus, addr: Word) -> Unbacked {
    let mut addrs = (0..3).map(|i| addr.wrapping_add(i));
    Unbacked(addrs.find(|&a| !bus.is_backed(a)).unwrap_or(addr))
}

/// The unit in which [`Ram`] notices that code changed, in trytes: 3⁵, a
/// ninth of a page, so 81 instructions.
pub const GRANULE: i64 = 243;

/// What a granule of RAM held when code in it was decoded: while the
/// version is the same, so is the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodeVersion(u64);

impl CodeVersion {
    /// A version that no granule has.
    pub const NONE: Self = Self(u64::MAX);
}

/// A contiguous block of RAM: `size` trytes starting at `base`, all zero.
#[derive(Clone)]
pub struct Ram {
    base: i64,
    cells: Vec<Tryte>,
    /// For each [`GRANULE`], a count that is odd while decoded code of it
    /// is kept. A write to an odd one makes it even, and watching it again
    /// makes it odd: so it never has the same odd value for two contents.
    versions: Vec<u64>,
    /// Whether a write changed a granule whose code is kept.
    code_written: bool,
}

impl Ram {
    /// RAM of `size` trytes starting at `base`.
    ///
    /// # Panics
    ///
    /// Panics if the block does not fit the address space, or `base` is
    /// not a multiple of 3.
    #[must_use]
    pub fn new(base: Word, size: usize) -> Self {
        let end = i128::from(base) + size as i128;
        assert!(
            end - 1 <= i128::from(Word::MAX),
            "RAM must fit the address space"
        );
        assert!(base.is_aligned(), "RAM must start at a word");
        Self {
            base: base.value(),
            cells: vec![Tryte::ZERO; size],
            versions: vec![0; size.div_ceil(GRANULE as usize)],
            code_written: false,
        }
    }

    /// The version of the code in a granule, or `None` if there is none of
    /// that number.
    #[must_use]
    #[inline]
    pub fn code_version(&self, granule: usize) -> Option<CodeVersion> {
        self.versions.get(granule).map(|&v| CodeVersion(v))
    }

    /// The number of the granule of `addr`, or `None` if it is not RAM.
    #[must_use]
    #[inline]
    pub fn granule(&self, addr: Word) -> Option<usize> {
        Some(self.index(addr)? / GRANULE as usize)
    }

    /// Starts to watch a granule, and returns its version: any later write
    /// to the granule changes it.
    ///
    /// # Panics
    ///
    /// Panics if there is no granule of that number.
    pub fn watch_code(&mut self, granule: usize) -> CodeVersion {
        self.versions[granule] |= 1;
        CodeVersion(self.versions[granule])
    }

    /// Whether a write changed code that was being watched, since the last
    /// call.
    #[inline]
    pub const fn take_code_written(&mut self) -> bool {
        core::mem::replace(&mut self.code_written, false)
    }

    /// Notes a write to `granule`.
    #[inline]
    fn wrote(&mut self, granule: usize) {
        let version = &mut self.versions[granule];
        if *version & 1 == 1 {
            *version += 1;
            self.code_written = true;
        }
    }

    /// The first address of RAM.
    #[must_use]
    pub fn base(&self) -> Word {
        Word::new(self.base.into()).expect("base is a word")
    }

    /// The number of trytes.
    #[must_use]
    pub fn size(&self) -> usize {
        self.cells.len()
    }

    /// The first address above RAM, as an integer (it may exceed the word range).
    #[must_use]
    pub fn end(&self) -> i128 {
        i128::from(self.base) + self.cells.len() as i128
    }

    /// The trytes of RAM, from `base` upward.
    #[must_use]
    pub fn as_slice(&self) -> &[Tryte] {
        &self.cells
    }

    /// The trytes of RAM from index `start`, `len` of them, to change: a
    /// row where the blitter draws (spec §9.8).
    ///
    /// # Panics
    ///
    /// Panics if they are not all RAM.
    #[must_use]
    pub fn cells_mut(&mut self, start: usize, len: usize) -> &mut [Tryte] {
        let end = start + len;
        assert!(end <= self.cells.len(), "the trytes must be RAM");
        if len > 0 {
            for granule in start / GRANULE as usize..=(end - 1) / GRANULE as usize {
                self.wrote(granule);
            }
        }
        &mut self.cells[start..end]
    }

    /// The `len` trytes from `addr`, if they are all RAM: where a device
    /// moves a block by DMA (spec §9.8).
    #[must_use]
    pub fn range_mut(&mut self, addr: Word, len: usize) -> Option<&mut [Tryte]> {
        let start = self.index(addr)?;
        let end = start.checked_add(len)?;
        (end <= self.cells.len()).then(|| self.cells_mut(start, len))
    }

    #[inline]
    fn index(&self, addr: Word) -> Option<usize> {
        let offset = addr.value().checked_sub(self.base)?;
        usize::try_from(offset)
            .ok()
            .filter(|&i| i < self.cells.len())
    }
}

impl core::fmt::Debug for Ram {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Ram")
            .field("base", &self.base)
            .field("size", &self.cells.len())
            .finish_non_exhaustive()
    }
}

impl Bus for Ram {
    #[inline]
    fn ram(&self) -> &Ram {
        self
    }

    #[inline]
    fn ram_mut(&mut self) -> &mut Ram {
        self
    }

    #[inline]
    fn read(&self, addr: Word) -> Result<Tryte, Unbacked> {
        self.index(addr)
            .map(|i| self.cells[i])
            .ok_or(Unbacked(addr))
    }

    #[inline]
    fn write(&mut self, addr: Word, value: Tryte) -> Result<(), Unbacked> {
        let i = self.index(addr).ok_or(Unbacked(addr))?;
        self.cells[i] = value;
        self.wrote(i / GRANULE as usize);
        Ok(())
    }

    #[inline]
    fn is_backed(&self, addr: Word) -> bool {
        self.index(addr).is_some()
    }

    #[allow(clippy::inline_always)] // the hot path of every block
    #[inline(always)]
    fn read_trytes(&self, addr: Word) -> Result<Word, Unbacked> {
        match self.index(addr).and_then(|i| self.cells.get(i..i + 3)) {
            Some(&[t0, t1, t2]) => Ok(Word::from_trytes([t0, t1, t2])),
            _ => Err(first_unbacked(self, addr)),
        }
    }

    #[allow(clippy::inline_always)] // the hot path of every block
    #[inline(always)]
    fn write_word(&mut self, addr: Word, value: Word) -> Result<(), Unbacked> {
        if let Some(i) = self.index(addr)
            && let Some(cells) = self.cells.get_mut(i..i + 3)
        {
            cells.copy_from_slice(&value.to_trytes());
            // `addr` and the base of RAM are multiples of 3, so the word
            // lies in one granule.
            debug_assert_eq!(i % 3, 0);
            self.wrote(i / GRANULE as usize);
            Ok(())
        } else {
            Err(first_unbacked(self, addr))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every way to write RAM changes the version of watched code, and
    /// nothing else does.
    #[test]
    fn writes_change_the_version_of_code() {
        let at = |i: i64| Word::new((19683 + i).into()).unwrap();
        let mut ram = Ram::new(at(0), 3 * 243);
        let one = Tryte::new(1).unwrap();
        let word = Word::new(1).unwrap();
        ram.write(at(300), one).unwrap();
        assert!(!ram.take_code_written(), "nothing was watched");
        assert_eq!(ram.granule(at(-1)), None);
        assert_eq!(ram.granule(at(729)), None);
        assert_eq!(
            (ram.granule(at(243)), ram.granule(at(485))),
            (Some(1), Some(1))
        );
        assert_eq!(ram.code_version(3), None);
        let mut check = |write: &dyn Fn(&mut Ram), changes: bool| {
            let before = ram.watch_code(1);
            assert_eq!(ram.code_version(1), Some(before));
            write(&mut ram);
            assert_eq!(ram.code_version(1) != Some(before), changes);
            assert_eq!(ram.take_code_written(), changes);
        };
        check(&|r| r.write(at(243), one).unwrap(), true);
        check(&|r| r.write(at(485), one).unwrap(), true);
        check(&|r| r.write(at(242), one).unwrap(), false);
        check(&|r| r.write(at(486), one).unwrap(), false);
        check(&|r| r.write_word(at(483), word).unwrap(), true);
        check(&|r| r.write_word(at(240), word).unwrap(), false);
        check(&|r| r.write_word(at(486), word).unwrap(), false);
        check(&|r| _ = r.range_mut(at(0), 729), true);
        check(&|r| _ = r.range_mut(at(0), 243), false);
        check(&|r| _ = r.range_mut(at(0), 244), true);
        check(&|r| _ = r.range_mut(at(0), 0), false);
        check(&|r| _ = r.cells_mut(485, 1), true);
        check(&|r| _ = r.cells_mut(0, 243), false);
        check(&|r| _ = r.cells_mut(486, 243), false);
        check(&|r| _ = r.cells_mut(300, 0), false);
        check(&|r| _ = r.as_slice(), false);
    }

    #[test]
    fn only_the_block_is_backed() {
        let base = Word::new(19683).unwrap();
        let mut ram = Ram::new(base, 3);
        assert!(!ram.is_backed(Word::new(19682).unwrap()));
        assert!(ram.is_backed(base));
        assert!(!ram.is_backed(Word::new(19686).unwrap()));
        let seven = Tryte::new(7).unwrap();
        ram.write(base.wrapping_add(2), seven).unwrap();
        assert_eq!(ram.read(base.wrapping_add(2)), Ok(seven));
        assert_eq!(ram.write(Word::ZERO, seven), Err(Unbacked(Word::ZERO)));
    }
}
