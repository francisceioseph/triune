//! TRIUNE program images (spec §9.5).
//!
//! Loading is split in two steps with separate errors: [`Image::parse`]
//! checks the text, which needs no machine, and [`Image::load`] checks the
//! image against a particular RAM (entry point, bounds, overlaps).

use core::fmt;
use core::str::FromStr;

use tisa::notation::{ParseError, parse_int};
use tisa::{Tryte, Word};

use crate::access::write_all;
use crate::bus::{Bus, Ram};
use crate::trap::Addr;

/// The first line of every image.
pub const HEADER: &str = "TRIUNE-IMAGE 1";

/// Trytes placed at consecutive addresses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// The address of the first tryte.
    pub start: Word,
    /// The contents.
    pub data: Vec<Tryte>,
}

/// A parsed program image: an entry point and the initial contents of RAM.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// The initial `pc`.
    pub entry: Word,
    /// The segments, in file order.
    pub segments: Vec<Segment>,
}

/// What is wrong with the text of an image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseErrorKind {
    /// The first line that is not blank or a comment is not `TRIUNE-IMAGE 1`.
    MissingHeader,
    /// No `entry` line.
    MissingEntry,
    /// A second `entry` line.
    DuplicateEntry,
    /// A `t` or `w` line before the first `segment`.
    DataBeforeSegment,
    /// A line that starts with an unknown keyword.
    UnknownKeyword(String),
    /// A line with the wrong number of values.
    WrongArity,
    /// A value that is not a number.
    BadNumber(String, ParseError),
    /// A `t` value outside ±9 841, or a word outside ±3 812 798 742 493.
    OutOfRange(String),
}

/// An error in the text of an image, with its line number (from 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseImageError {
    /// The line, or `None` for an error about the whole file.
    pub line: Option<usize>,
    /// What is wrong.
    pub kind: ParseErrorKind,
}

impl fmt::Display for ParseImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(line) = self.line {
            write!(f, "line {line}: ")?;
        }
        match &self.kind {
            ParseErrorKind::MissingHeader => write!(f, "expected the header {HEADER:?}"),
            ParseErrorKind::MissingEntry => f.write_str("no entry line"),
            ParseErrorKind::DuplicateEntry => f.write_str("a second entry line"),
            ParseErrorKind::DataBeforeSegment => f.write_str("data before the first segment line"),
            ParseErrorKind::UnknownKeyword(k) => write!(f, "unknown keyword {k:?}"),
            ParseErrorKind::WrongArity => f.write_str("wrong number of values"),
            ParseErrorKind::BadNumber(s, e) => write!(f, "{s:?}: {e}"),
            ParseErrorKind::OutOfRange(s) => write!(f, "{s:?} is out of range"),
        }
    }
}

impl std::error::Error for ParseImageError {}

/// Why an image does not fit a machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// The entry address is not a multiple of 3, or not inside RAM.
    BadEntry(Word),
    /// A tryte lies outside RAM.
    OutsideRam(Word),
    /// Two segments write the same tryte.
    Overlap(Word),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::BadEntry(a) => write!(f, "entry {} is not a multiple of 3 inside RAM", Addr(a)),
            Self::OutsideRam(a) => write!(f, "data at {} is outside RAM", Addr(a)),
            Self::Overlap(a) => write!(f, "two segments write the tryte at {}", Addr(a)),
        }
    }
}

impl std::error::Error for LoadError {}

fn number<T>(s: &str, convert: fn(i128) -> Option<T>) -> Result<T, ParseErrorKind> {
    let v = parse_int(s).map_err(|e| ParseErrorKind::BadNumber(s.to_owned(), e))?;
    convert(v).ok_or_else(|| ParseErrorKind::OutOfRange(s.to_owned()))
}

impl Image {
    /// Parses the text of an image.
    ///
    /// # Errors
    ///
    /// Returns the first error found, with its line number.
    pub fn parse(text: &str) -> Result<Self, ParseImageError> {
        let mut header_seen = false;
        let mut entry = None;
        let mut segments: Vec<Segment> = Vec::new();

        for (index, raw) in text.lines().enumerate() {
            let at = |kind| ParseImageError {
                line: Some(index + 1),
                kind,
            };
            let content = raw.split_once('#').map_or(raw, |(before, _)| before);
            let mut tokens = content.split_whitespace();
            let Some(keyword) = tokens.next() else {
                continue;
            };
            let values: Vec<&str> = tokens.collect();

            if !header_seen {
                if keyword == "TRIUNE-IMAGE" && values == ["1"] {
                    header_seen = true;
                    continue;
                }
                return Err(at(ParseErrorKind::MissingHeader));
            }
            match keyword {
                "entry" | "segment" => {
                    let [value] = values[..] else {
                        return Err(at(ParseErrorKind::WrongArity));
                    };
                    let addr = number(value, Word::new).map_err(at)?;
                    if keyword == "segment" {
                        segments.push(Segment {
                            start: addr,
                            data: Vec::new(),
                        });
                    } else if entry.replace(addr).is_some() {
                        return Err(at(ParseErrorKind::DuplicateEntry));
                    }
                }
                "t" | "w" => {
                    if values.is_empty() {
                        return Err(at(ParseErrorKind::WrongArity));
                    }
                    let segment = segments
                        .last_mut()
                        .ok_or_else(|| at(ParseErrorKind::DataBeforeSegment))?;
                    for value in values {
                        if keyword == "t" {
                            segment.data.push(number(value, Tryte::new).map_err(at)?);
                        } else {
                            segment
                                .data
                                .extend(number(value, Word::new).map_err(at)?.to_trytes());
                        }
                    }
                }
                other => return Err(at(ParseErrorKind::UnknownKeyword(other.to_owned()))),
            }
        }

        let whole = |kind| ParseImageError { line: None, kind };
        if !header_seen {
            return Err(whole(ParseErrorKind::MissingHeader));
        }
        let entry = entry.ok_or_else(|| whole(ParseErrorKind::MissingEntry))?;
        Ok(Self { entry, segments })
    }

    /// Checks the image against `ram` and copies its segments into it.
    ///
    /// # Errors
    ///
    /// Returns a [`LoadError`] if the entry point is invalid, a tryte lies
    /// outside RAM, or two segments overlap. RAM is unchanged on error.
    pub fn load(&self, ram: &mut Ram) -> Result<(), LoadError> {
        let inside = |addr: i128| addr >= i128::from(ram.base()) && addr < ram.end();
        if !self.entry.is_aligned() || !inside(self.entry.into()) {
            return Err(LoadError::BadEntry(self.entry));
        }

        let mut spans: Vec<(i128, i128)> = Vec::new();
        for segment in self.segments.iter().filter(|s| !s.data.is_empty()) {
            let start = i128::from(segment.start);
            let end = start + segment.data.len() as i128;
            if !inside(start) {
                return Err(LoadError::OutsideRam(segment.start));
            }
            if end > ram.end() {
                return Err(LoadError::OutsideRam(Word::wrapping(ram.end())));
            }
            spans.push((start, end));
        }
        spans.sort_unstable();
        for pair in spans.windows(2) {
            let ((_, end), (next, _)) = (pair[0], pair[1]);
            if next < end {
                return Err(LoadError::Overlap(Word::wrapping(next)));
            }
        }

        for segment in &self.segments {
            write_all(ram, segment.start, &segment.data).expect("bounds checked above");
        }
        debug_assert!(ram.is_backed(self.entry));
        Ok(())
    }
}

impl FromStr for Image {
    type Err = ParseImageError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(v: i64) -> Word {
        Word::new(v.into()).unwrap()
    }

    fn err(text: &str) -> ParseImageError {
        Image::parse(text).unwrap_err()
    }

    #[test]
    fn parses_all_line_kinds() {
        let image = Image::parse(
            "# a comment\n\nTRIUNE-IMAGE 1\nentry 0h1000 # start\nsegment 19683\nw 0h91 1\nt 0t1T0 -5\n",
        )
        .unwrap();
        assert_eq!(image.entry, w(19683));
        let trytes: Vec<i16> = image.segments[0].data.iter().map(|t| t.value()).collect();
        // 0h91 = 244 is one tryte; the word 1 is 1, 0, 0.
        assert_eq!(trytes, [244, 0, 0, 1, 0, 0, 6, -5]);
    }

    #[test]
    fn rejects_malformed_images() {
        assert_eq!(err("").kind, ParseErrorKind::MissingHeader);
        assert_eq!(err("entry 0\n").kind, ParseErrorKind::MissingHeader);
        assert_eq!(err("TRIUNE-IMAGE 2\n").kind, ParseErrorKind::MissingHeader);
        assert_eq!(err("TRIUNE-IMAGE 1\n").kind, ParseErrorKind::MissingEntry);
        assert_eq!(
            err("TRIUNE-IMAGE 1\nentry 3\nentry 3").kind,
            ParseErrorKind::DuplicateEntry
        );
        let e = err("TRIUNE-IMAGE 1\nentry 3\nt 1");
        assert_eq!(
            (e.line, e.kind),
            (Some(3), ParseErrorKind::DataBeforeSegment)
        );
        assert_eq!(
            err("TRIUNE-IMAGE 1\nsegment 3\nt 9842").kind,
            ParseErrorKind::OutOfRange("9842".into())
        );
        assert_eq!(
            err("TRIUNE-IMAGE 1\nbyte 3").kind,
            ParseErrorKind::UnknownKeyword("byte".into())
        );
        assert_eq!(
            err("TRIUNE-IMAGE 1\nentry").kind,
            ParseErrorKind::WrongArity
        );
    }

    #[test]
    fn load_checks_the_machine() {
        let ram = || Ram::new(w(19683), 19683);
        let load = |text: &str| Image::parse(text).unwrap().load(&mut ram());
        assert_eq!(
            load("TRIUNE-IMAGE 1\nentry 19684"),
            Err(LoadError::BadEntry(w(19684)))
        );
        assert_eq!(
            load("TRIUNE-IMAGE 1\nentry 0"),
            Err(LoadError::BadEntry(w(0)))
        );
        assert_eq!(
            load("TRIUNE-IMAGE 1\nentry 19683\nsegment 39363\nt 1 2 3 4"),
            Err(LoadError::OutsideRam(w(39366)))
        );
        assert_eq!(
            load("TRIUNE-IMAGE 1\nentry 19683\nsegment 19683\nw 1\nsegment 19685\nt 1"),
            Err(LoadError::Overlap(w(19685)))
        );
        let mut r = ram();
        Image::parse("TRIUNE-IMAGE 1\nentry 19683\nsegment 19686\nt 7")
            .unwrap()
            .load(&mut r)
            .unwrap();
        assert_eq!(r.as_slice()[3].value(), 7);
    }
}
