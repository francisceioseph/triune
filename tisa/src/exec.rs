//! TRIUNE executables (spec §12.6): the programs and shared libraries Triune
//! OS loads, written as tryte pairs with a header of 28 words.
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
pub const VERSION: i64 = 2;
/// The number of words in the header.
pub const HEADER_WORDS: usize = 12 + 4 * MAX_USES;
/// The most libraries that an executable may use.
pub const MAX_USES: usize = 4;
/// The most characters in a library's name: 3 words of 3 trytes.
pub const MAX_NAME: usize = 9;
/// The number of octets in the header: 28 words of 3 trytes of 2 octets.
pub const HEADER_OCTETS: usize = HEADER_WORDS * 3 * 2;
/// The size of a page, to which every segment is aligned (spec §8.2).
pub const PAGE: i64 = paging::PAGE_SIZE;

/// A library that an executable uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Uses {
    /// Its name.
    pub name: String,
    /// The stamp it must have.
    pub stamp: Word,
}

/// A program for Triune OS, or a library that programs share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Executable {
    /// 0 for a program; for a library, what [`Executable::content_stamp`] gives.
    pub stamp: Word,
    /// The initial `pc` of a program; 0 for a library.
    pub entry: Word,
    /// The address of the text segment.
    pub text_base: Word,
    /// The text segment: `.text`.
    pub text: Vec<Tryte>,
    /// The address of the constants.
    pub rodata_base: Word,
    /// The constants: `.rodata`.
    pub rodata: Vec<Tryte>,
    /// The address of the data segment.
    pub data_base: Word,
    /// The initialized part of the data segment: `.data`.
    pub data: Vec<Tryte>,
    /// The number of zero trytes after `.data`.
    pub bss_size: u64,
    /// The libraries it uses, at most [`MAX_USES`].
    pub uses: Vec<Uses>,
}

/// Why a file is not a valid executable (spec §12.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecError {
    /// The file is shorter than the header.
    TooShort(usize),
    /// `magic` is not `TXE`.
    Magic,
    /// `version` is not 2.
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
    /// This segment starts before the one before it ends.
    Overlap(&'static str),
    /// The data segment ends past the last valid virtual address.
    OutOfRange,
    /// The entry is not a multiple of 3 in the text segment, or not 0 in a
    /// library.
    Entry,
    /// It uses fewer than 0 libraries or more than [`MAX_USES`].
    Uses(i128),
    /// The name of a library is empty or too long, or holds a character
    /// outside `!` … `~`, or `/`.
    Name,
    /// The stamp of a library is not that of its contents, or one it uses
    /// has the stamp 0.
    Stamp,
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
            Self::Overlap(field) => write!(f, "{field} is inside the segment before it"),
            Self::OutOfRange => f.write_str("the data segment ends past the last virtual address"),
            Self::Entry => f.write_str("the entry is not a multiple of 3 in the text segment"),
            Self::Uses(n) => write!(f, "{n} libraries used, not 0 to {MAX_USES}"),
            Self::Name => f.write_str("the name of a library is not valid"),
            Self::Stamp => f.write_str("a library's stamp is not that of its contents"),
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

/// The words of a library's name: a character in each tryte, then zeros.
fn name_words(name: &str) -> [Word; MAX_NAME / 3] {
    let at = |i: usize| i128::from(name.as_bytes().get(i).copied().unwrap_or(0));
    core::array::from_fn(|w| {
        let v = at(3 * w) + TRYTE_BASE * (at(3 * w + 1) + TRYTE_BASE * at(3 * w + 2));
        Word::new(v).expect("three octets fit a word")
    })
}

/// Whether `name` may name a library (spec §12.6).
#[must_use]
pub fn is_name(name: &str) -> bool {
    (1..=MAX_NAME).contains(&name.len())
        && name.bytes().all(|c| (33..=126).contains(&c) && c != b'/')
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
        let page = i128::from(PAGE);
        let mut end = page;
        for (name, base, size) in [
            ("text_base", self.text_base, self.text.len() as i128),
            ("rodata_base", self.rodata_base, self.rodata.len() as i128),
            (
                "data_base",
                self.data_base,
                self.data.len() as i128 + i128::from(self.bss_size),
            ),
        ] {
            let base = i128::from(base);
            if base % page != 0 {
                return Err(ExecError::Unaligned(name));
            }
            if base < end {
                return Err(if name == "text_base" {
                    ExecError::PageZero
                } else {
                    ExecError::Overlap(name)
                });
            }
            end = base + size;
        }
        if !Word::new(end - 1).is_some_and(paging::is_valid) {
            return Err(ExecError::OutOfRange);
        }
        let entry = i128::from(self.entry);
        let text_base = i128::from(self.text_base);
        let in_text =
            entry % 3 == 0 && entry >= text_base && entry < text_base + self.text.len() as i128;
        let library = self.stamp != Word::ZERO;
        if if library { entry != 0 } else { !in_text } {
            return Err(ExecError::Entry);
        }
        if self.uses.len() > MAX_USES {
            return Err(ExecError::Uses(self.uses.len() as i128));
        }
        if !self.uses.iter().all(|u| is_name(&u.name)) {
            return Err(ExecError::Name);
        }
        if self.uses.iter().any(|u| u.stamp == Word::ZERO)
            || (library && self.stamp != self.content_stamp())
        {
            return Err(ExecError::Stamp);
        }
        Ok(())
    }

    /// The trytes of the file, with the stamp 0.
    fn unstamped(&self) -> impl Iterator<Item = Tryte> {
        let mut header = self.header();
        header[2] = Word::ZERO;
        let segments = [&self.text, &self.rodata, &self.data];
        header
            .into_iter()
            .flat_map(word_trytes)
            .chain(segments.into_iter().flat_map(|s| s.iter().copied()))
    }

    /// The stamp of a library with these contents (spec §12.6): the trytes of
    /// the file, with 0 for the stamp, as the digits of a number in base
    /// 1 000 001, the first the most significant, modulo 3²⁷; or 1 if that is
    /// 0.
    #[must_use]
    pub fn content_stamp(&self) -> Word {
        let stamp = self.unstamped().fold(Word::ZERO, |s, t| {
            Word::wrapping(i128::from(s) * 1_000_001 + i128::from(t.value()))
        });
        if stamp == Word::ZERO {
            Word::new(1).expect("a word")
        } else {
            stamp
        }
    }

    /// The header's words.
    #[must_use]
    pub fn header(&self) -> [Word; HEADER_WORDS] {
        let [a, b, c] = MAGIC.map(i128::from);
        let magic = Word::new(a + TRYTE_BASE * (b + TRYTE_BASE * c)).expect("a word");
        let mut words = vec![
            magic,
            count(VERSION as usize),
            self.stamp,
            self.entry,
            self.text_base,
            count(self.text.len()),
            self.rodata_base,
            count(self.rodata.len()),
            self.data_base,
            count(self.data.len()),
            Word::new(self.bss_size.into()).expect("checked against the address space"),
            count(self.uses.len()),
        ];
        for u in self.uses.iter().take(MAX_USES) {
            words.extend(name_words(&u.name));
            words.push(u.stamp);
        }
        words.resize(HEADER_WORDS, Word::ZERO);
        words.try_into().expect("resized")
    }

    /// Writes the file: the header, then the text, the constants and the
    /// data, each tryte as 2 octets.
    #[must_use]
    pub fn to_octets(&self) -> Vec<u8> {
        let header = self.header().into_iter().flat_map(word_trytes);
        header
            .chain(self.text.iter().copied())
            .chain(self.rodata.iter().copied())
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
        let (text_size, rodata_size) = (size(5, "text_size")?, size(7, "rodata_size")?);
        let (data_size, bss_size) = (size(9, "data_size")?, size(10, "bss_size")?);
        let number = field(11);
        if !(0..=MAX_USES as i128).contains(&number) {
            return Err(ExecError::Uses(number));
        }
        let mut uses = Vec::new();
        for i in 0..number as usize {
            let at = 12 + 4 * i;
            let chars: Vec<u8> = header[3 * at..3 * at + MAX_NAME]
                .iter()
                .map(|t| u8::try_from(t.value()).map_err(|_| ExecError::Name))
                .collect::<Result<_, _>>()?;
            let length = chars.iter().position(|&c| c == 0).unwrap_or(MAX_NAME);
            if chars[length..].iter().any(|&c| c != 0) {
                return Err(ExecError::Name);
            }
            let name = String::from_utf8(chars[..length].to_vec()).map_err(|_| ExecError::Name)?;
            let stamp = Word::new(field(at + 3)).expect("three trytes are a word");
            uses.push(Uses { name, stamp });
        }
        let expected = HEADER_OCTETS as i128 + 2 * (text_size + rodata_size + data_size);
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
        let (text, body) = body.split_at(text_size as usize);
        let (rodata, data) = body.split_at(rodata_size as usize);
        let word = |n: usize| Word::new(field(n)).expect("three trytes are a word");
        let exec = Self {
            stamp: word(2),
            entry: word(3),
            text_base: word(4),
            text: text.to_vec(),
            rodata_base: word(6),
            rodata: rodata.to_vec(),
            data_base: word(8),
            data: data.to_vec(),
            bss_size: bss_size as u64,
            uses,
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
            stamp: Word::ZERO,
            entry: w(19_686),
            text_base: w(19_683),
            text: vec![t(1), t(-2), t(3), t(9841), t(-9841), t(0)],
            rodata_base: w(21_870),
            rodata: vec![t(65), t(66)],
            data_base: w(24_057),
            data: vec![t(7), t(-7), t(0)],
            bss_size: 100,
            uses: vec![Uses {
                name: "libc".into(),
                stamp: w(-5),
            }],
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
        assert_eq!(octets.len(), HEADER_OCTETS + 2 * 11);
        assert_eq!(HEADER_OCTETS, 168);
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
            reject(&|e| e.data_base = w(24_060)),
            ExecError::Unaligned("data_base")
        );
        assert_eq!(
            reject(&|e| {
                e.text_base = Word::ZERO;
                e.entry = Word::ZERO;
            }),
            ExecError::PageZero
        );
        assert_eq!(
            reject(&|e| e.rodata_base = w(19_683)),
            ExecError::Overlap("rodata_base")
        );
        assert_eq!(
            reject(&|e| e.data_base = w(21_870)),
            ExecError::Overlap("data_base")
        );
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
    fn a_library_carries_the_stamp_of_its_contents() {
        let mut lib = sample();
        lib.entry = Word::ZERO;
        lib.stamp = lib.content_stamp();
        let octets = lib.to_octets();
        assert_eq!(Executable::from_octets(&octets), Ok(lib.clone()));
        // Any tryte that changes changes the stamp.
        let mut other = lib.clone();
        other.data[2] = t(1);
        assert_ne!(other.content_stamp(), lib.stamp);
        assert_eq!(
            Executable::from_octets(&other.to_octets()),
            Err(ExecError::Stamp)
        );
        let mut other = lib.clone();
        other.entry = other.text_base;
        assert_eq!(other.check(), Err(ExecError::Entry));
        for name in ["", "a/b", "tencharact", "a b", "é"] {
            let mut other = lib.clone();
            other.uses[0].name = name.into();
            assert_eq!(other.check(), Err(ExecError::Name), "{name}");
        }
    }

    #[test]
    fn a_reader_rejects_bad_encodings() {
        let good = sample().to_octets();
        assert_eq!(
            Executable::from_octets(&good[..167]),
            Err(ExecError::TooShort(167))
        );
        let mut bad = good.clone();
        bad[0] = 85;
        assert_eq!(Executable::from_octets(&bad), Err(ExecError::Magic));
        let mut bad = good.clone();
        bad[6] = 1;
        assert_eq!(Executable::from_octets(&bad), Err(ExecError::Version(1)));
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
        // A negative bss_size: word 10 starts at octet 60.
        let mut bad = good;
        bad[60..62].copy_from_slice(&(-1_i16).to_le_bytes());
        bad[62..66].fill(0);
        assert_eq!(
            Executable::from_octets(&bad),
            Err(ExecError::NegativeSize("bss_size"))
        );
    }
}
