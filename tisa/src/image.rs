//! TRIUNE program images (spec §9.5): parsing and writing the
//! `TRIUNE-IMAGE 1` text format.
//!
//! This module only handles the text. Checking an image against a machine
//! (entry point, RAM bounds, overlaps) is the loader's job, in `tvm`.

use core::fmt;
use core::str::FromStr;

use crate::notation::{Hept, ParseError, parse_int};
use crate::ternary::{Tryte, Word};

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
}

impl FromStr for Image {
    type Err = ParseImageError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// Writes the image in canonical form: the header, `entry`, and each segment
/// as `t` lines of at most 12 trytes. Parsing the text gives back the image.
impl fmt::Display for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{HEADER}")?;
        writeln!(f, "entry {}", Hept(self.entry.into()))?;
        for segment in &self.segments {
            writeln!(f, "segment {}", Hept(segment.start.into()))?;
            for chunk in segment.data.chunks(12) {
                f.write_str("t")?;
                for t in chunk {
                    write!(f, " {t}")?;
                }
                writeln!(f)?;
            }
        }
        Ok(())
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
    fn display_round_trips() {
        let text =
            "TRIUNE-IMAGE 1\nentry 0h1000\nsegment 0h1000\nw 0h91 -5\nsegment 30000\nt 1 2 3\n";
        let image = Image::parse(text).unwrap();
        assert_eq!(Image::parse(&image.to_string()), Ok(image));
    }
}
