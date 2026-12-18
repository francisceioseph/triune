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

/// A contiguous block of RAM: `size` trytes starting at `base`, all zero.
#[derive(Clone)]
pub struct Ram {
    base: i64,
    cells: Vec<Tryte>,
}

impl Ram {
    /// RAM of `size` trytes starting at `base`.
    ///
    /// # Panics
    ///
    /// Panics if the block does not fit the address space.
    #[must_use]
    pub fn new(base: Word, size: usize) -> Self {
        let end = i128::from(base) + size as i128;
        assert!(
            end - 1 <= i128::from(Word::MAX),
            "RAM must fit the address space"
        );
        Self {
            base: base.value(),
            cells: vec![Tryte::ZERO; size],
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

    /// The trytes of RAM, to change, from `base` upward: where the blitter
    /// draws (spec §9.8).
    #[must_use]
    pub fn as_mut_slice(&mut self) -> &mut [Tryte] {
        &mut self.cells
    }

    /// The `len` trytes from `addr`, if they are all RAM: where a device
    /// moves a block by DMA (spec §9.8).
    #[must_use]
    pub fn range_mut(&mut self, addr: Word, len: usize) -> Option<&mut [Tryte]> {
        let start = self.index(addr)?;
        self.cells.get_mut(start..start.checked_add(len)?)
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
    fn read(&self, addr: Word) -> Result<Tryte, Unbacked> {
        self.index(addr)
            .map(|i| self.cells[i])
            .ok_or(Unbacked(addr))
    }

    #[inline]
    fn write(&mut self, addr: Word, value: Tryte) -> Result<(), Unbacked> {
        let i = self.index(addr).ok_or(Unbacked(addr))?;
        self.cells[i] = value;
        Ok(())
    }

    #[inline]
    fn is_backed(&self, addr: Word) -> bool {
        self.index(addr).is_some()
    }

    #[inline]
    fn read_trytes(&self, addr: Word) -> Result<Word, Unbacked> {
        match self.index(addr).and_then(|i| self.cells.get(i..i + 3)) {
            Some(&[t0, t1, t2]) => Ok(Word::from_trytes([t0, t1, t2])),
            _ => Err(first_unbacked(self, addr)),
        }
    }

    #[inline]
    fn write_word(&mut self, addr: Word, value: Word) -> Result<(), Unbacked> {
        let i = self.index(addr);
        match i.and_then(|i| self.cells.get_mut(i..i + 3)) {
            Some(cells) => {
                cells.copy_from_slice(&value.to_trytes());
                Ok(())
            }
            None => Err(first_unbacked(self, addr)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
