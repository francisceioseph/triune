//! TRIUNE executables (spec §12.6): the programs Triune OS loads, written as
//! tryte pairs with a header of 8 words.
//!
//! [`Executable::to_octets`] writes the file and [`Executable::from_octets`]
//! reads it, checking every rule of the specification, so that a kernel's
//! loader and the tests share one definition.

use core::fmt;

use crate::paging;
use crate::ternary::{Tryte, Word};

/// The trytes of `magic`: `T`, `X` and `E` in ASCII.
pub const MAGIC: [i16; 3] = [84, 88, 69];
/// The only version.
pub const VERSION: i64 = 1;
/// The number of words in the header.
pub const HEADER_WORDS: usize = 8;
/// The number of octets in the header: 8 words of 3 trytes of 2 octets.
pub const HEADER_OCTETS: usize = HEADER_WORDS * 3 * 2;
/// The size of a page, to which both segments are aligned (spec §8.2).
pub const PAGE: i64 = paging::PAGE_SIZE;

/// A program for Triune OS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Executable {
    /// The initial `pc`.
    pub entry: Word,
    /// The address of the text segment.
    pub text_base: Word,
    /// The text segment: `.text` and `.rodata`.
    pub text: Vec<Tryte>,
    /// The address of the data segment.
    pub data_base: Word,
    /// The initialized part of the data segment: `.data`.
    pub data: Vec<Tryte>,
    /// The number of zero trytes after `.data`.
    pub bss_size: u64,
}

/// Why a file is not a valid executable (spec §12.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecError {
    /// The file is shorter than the header.
    TooShort(usize),
    /// `magic` is not `TXE`.
    Magic,
    /// `version` is not 1.
    Version(i128),
    /// The file's length does not match the sizes in the header.
    Length {
        /// The length the header implies.
        expected: i128,
        /// The file's length.
        actual: usize,
    },
    /// The octet pair at this offset is not a tryte.
    NotATryte(usize),
    /// A size is negative.
    NegativeSize(&'static str),
    /// The text segment is empty.
    EmptyText,
    /// A segment's address is not a multiple of a page.
    Unaligned(&'static str),
    /// The text segment starts in page 0.
    PageZero,
    /// The data segment starts before the text segment ends.
    Overlap,
    /// The data segment ends past the last valid virtual address.
    OutOfRange,
    /// The entry is not a multiple of 3 in the text segment.
    Entry,
}

impl fmt::Display for ExecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort(n) => write!(f, "{n} octets is shorter than the header"),
            Self::Magic => f.write_str("not a TRIUNE executable: wrong magic"),
            Self::Version(v) => write!(f, "unknown version {v}"),
            Self::Length { expected, actual } => {
                write!(
                    f,
                    "the header implies {expected} octets, the file has {actual}"
                )
            }
            Self::NotATryte(at) => write!(f, "the octets at {at} are not a tryte"),
            Self::NegativeSize(field) => write!(f, "{field} is negative"),
            Self::EmptyText => f.write_str("the text segment is empty"),
            Self::Unaligned(field) => write!(f, "{field} is not a multiple of {PAGE}"),
            Self::PageZero => f.write_str("the text segment starts in page 0"),
            Self::Overlap => f.write_str("the data segment starts inside the text segment"),
            Self::OutOfRange => f.write_str("the data segment ends past the last virtual address"),
            Self::Entry => f.write_str("the entry is not a multiple of 3 in the text segment"),
        }
    }
}

impl std::error::Error for ExecError {}

/// The base of a word's trytes: 3⁹.
const TRYTE_BASE: i128 = 19_683;

/// The three trytes of `v`, least significant first (spec §3.2).
fn word_trytes(v: Word) -> [Tryte; 3] {
    let mut v = i128::from(v);
    core::array::from_fn(|_| {
        let t = Tryte::wrapping(v);
        v = (v - i128::from(t.value())) / TRYTE_BASE;
        t
    })
}

/// The word made of three trytes, least significant first.
fn trytes_word(t: &[Tryte]) -> i128 {
    t.iter()
        .rev()
        .fold(0, |acc, t| acc * TRYTE_BASE + i128::from(t.value()))
}

/// A word that holds a count, for the header.
fn count(n: usize) -> Word {
    Word::new(n as i128).expect("a segment's size fits a word")
}

impl Executable {
    /// Checks the rules of spec §12.6 that do not concern the encoding.
    ///
    /// # Errors
    ///
    /// Returns the first rule the executable breaks.
    pub fn check(&self) -> Result<(), ExecError> {
        if self.text.is_empty() {
            return Err(ExecError::EmptyText);
        }
        let text_base = i128::from(self.text_base);
        let data_base = i128::from(self.data_base);
        if text_base % i128::from(PAGE) != 0 {
            return Err(ExecError::Unaligned("text_base"));
        }
        if data_base % i128::from(PAGE) != 0 {
            return Err(ExecError::Unaligned("data_base"));
        }
        if text_base < i128::from(PAGE) {
            return Err(ExecError::PageZero);
        }
        let text_end = text_base + self.text.len() as i128;
        if data_base < text_end {
            return Err(ExecError::Overlap);
        }
        let last = data_base + self.data.len() as i128 + i128::from(self.bss_size) - 1;
        if !Word::new(last).is_some_and(paging::is_valid) {
            return Err(ExecError::OutOfRange);
        }
        let entry = i128::from(self.entry);
        if entry % 3 != 0 || entry < text_base || entry >= text_end {
            return Err(ExecError::Entry);
        }
        Ok(())
    }

    /// The header's 8 words.
    #[must_use]
    pub fn header(&self) -> [Word; HEADER_WORDS] {
        let [a, b, c] = MAGIC.map(i128::from);
        let magic = Word::new(a + TRYTE_BASE * (b + TRYTE_BASE * c)).expect("a word");
        [
            magic,
            count(VERSION as usize),
            self.entry,
            self.text_base,
            count(self.text.len()),
            self.data_base,
            count(self.data.len()),
            Word::new(self.bss_size.into()).expect("checked against the address space"),
        ]
    }

    /// Writes the file: the header, then the text and data segments, each
    /// tryte as 2 octets.
    #[must_use]
    pub fn to_octets(&self) -> Vec<u8> {
        let header = self.header().into_iter().flat_map(word_trytes);
        header
            .chain(self.text.iter().copied())
            .chain(self.data.iter().copied())
            .flat_map(|t| t.value().to_le_bytes())
            .collect()
    }

    /// Reads a file and checks it (spec §12.6).
    ///
    /// # Errors
    ///
    /// Returns the first rule the file breaks.
    pub fn from_octets(octets: &[u8]) -> Result<Self, ExecError> {
        if octets.len() < HEADER_OCTETS {
            return Err(ExecError::TooShort(octets.len()));
        }
        let tryte_at = |i: usize| {
            let v = i16::from_le_bytes([octets[i], octets[i + 1]]);
            Tryte::new(v.into()).ok_or(ExecError::NotATryte(i))
        };
        let header: Vec<Tryte> = (0..HEADER_OCTETS)
            .step_by(2)
            .map(tryte_at)
            .collect::<Result<_, _>>()?;
        let field = |n: usize| trytes_word(&header[3 * n..3 * n + 3]);
        if header[..3].iter().map(|t| t.value()).ne(MAGIC) {
            return Err(ExecError::Magic);
        }
        if field(1) != i128::from(VERSION) {
            return Err(ExecError::Version(field(1)));
        }
        let size = |n: usize, name| {
            let v = field(n);
            if v < 0 {
                Err(ExecError::NegativeSize(name))
            } else {
                Ok(v)
            }
        };
        let (text_size, data_size) = (size(4, "text_size")?, size(6, "data_size")?);
        let bss_size = size(7, "bss_size")?;
        let expected = HEADER_OCTETS as i128 + 2 * (text_size + data_size);
        if expected != octets.len() as i128 {
            return Err(ExecError::Length {
                expected,
                actual: octets.len(),
            });
        }
        let body: Vec<Tryte> = (HEADER_OCTETS..octets.len())
            .step_by(2)
            .map(tryte_at)
            .collect::<Result<_, _>>()?;
        let (text, data) = body.split_at(text_size as usize);
        let word = |n: usize| Word::new(field(n)).expect("three trytes are a word");
        let exec = Self {
            entry: word(2),
            text_base: word(3),
            text: text.to_vec(),
            data_base: word(5),
            data: data.to_vec(),
            bss_size: bss_size as u64,
        };
        exec.check()?;
        Ok(exec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(v: i128) -> Word {
        Word::new(v).unwrap()
    }

    fn t(v: i128) -> Tryte {
        Tryte::new(v).unwrap()
    }

    fn sample() -> Executable {
        Executable {
            entry: w(19_686),
            text_base: w(19_683),
            text: vec![t(1), t(-2), t(3), t(9841), t(-9841), t(0)],
            data_base: w(21_870),
            data: vec![t(7), t(-7), t(0)],
            bss_size: 100,
        }
    }

    #[test]
    fn the_magic_is_the_word_of_the_spec() {
        // `0h3M037033` (= 26733745929), spec §12.6.
        assert_eq!(sample().header()[0], w(26_733_745_929));
    }

    #[test]
    fn a_file_round_trips() {
        let e = sample();
        let octets = e.to_octets();
        assert_eq!(octets.len(), HEADER_OCTETS + 2 * 9);
        // The first tryte pair is `T`, little-endian.
        assert_eq!(octets[..6], [84, 0, 88, 0, 69, 0]);
        assert_eq!(Executable::from_octets(&octets), Ok(e));
    }

    #[test]
    fn negative_trytes_are_twos_complement() {
        let octets = sample().to_octets();
        // −2 is 0xFFFE, little-endian.
        assert_eq!(octets[HEADER_OCTETS + 2..HEADER_OCTETS + 4], [0xFE, 0xFF]);
    }

    #[test]
    fn a_reader_rejects_what_the_spec_rejects() {
        let reject = |f: &dyn Fn(&mut Executable)| {
            let mut e = sample();
            f(&mut e);
            Executable::from_octets(&e.to_octets()).unwrap_err()
        };
        assert_eq!(reject(&|e| e.text.clear()), ExecError::EmptyText);
        assert_eq!(
            reject(&|e| e.text_base = w(19_686)),
            ExecError::Unaligned("text_base")
        );
        assert_eq!(
            reject(&|e| e.data_base = w(21_873)),
            ExecError::Unaligned("data_base")
        );
        assert_eq!(
            reject(&|e| {
                e.text_base = Word::ZERO;
                e.entry = Word::ZERO;
            }),
            ExecError::PageZero
        );
        assert_eq!(reject(&|e| e.data_base = w(19_683)), ExecError::Overlap);
        assert_eq!(reject(&|e| e.entry = w(19_684)), ExecError::Entry);
        assert_eq!(reject(&|e| e.entry = w(19_689)), ExecError::Entry);
        // The last valid page is 193 710 244; a data segment that reaches the
        // next one is out of range.
        assert_eq!(
            reject(&|e| {
                e.data_base = w(193_710_244 * 2187);
                e.bss_size = 2187;
            }),
            ExecError::OutOfRange
        );
    }

    #[test]
    fn a_reader_rejects_bad_encodings() {
        let good = sample().to_octets();
        assert_eq!(
            Executable::from_octets(&good[..47]),
            Err(ExecError::TooShort(47))
        );
        let mut bad = good.clone();
        bad[0] = 85;
        assert_eq!(Executable::from_octets(&bad), Err(ExecError::Magic));
        let mut bad = good.clone();
        bad[6] = 2;
        assert_eq!(Executable::from_octets(&bad), Err(ExecError::Version(2)));
        let mut bad = good.clone();
        bad.push(0);
        assert!(matches!(
            Executable::from_octets(&bad),
            Err(ExecError::Length { .. })
        ));
        // 9842 = 0x2672 is not a tryte.
        let mut bad = good.clone();
        bad[HEADER_OCTETS..HEADER_OCTETS + 2].copy_from_slice(&[0x72, 0x26]);
        assert_eq!(
            Executable::from_octets(&bad),
            Err(ExecError::NotATryte(HEADER_OCTETS))
        );
        // A negative bss_size: word 7 starts at octet 42.
        let mut bad = good;
        bad[42..44].copy_from_slice(&(-1_i16).to_le_bytes());
        bad[44..48].fill(0);
        assert_eq!(
            Executable::from_octets(&bad),
            Err(ExecError::NegativeSize("bss_size"))
        );
    }
}
