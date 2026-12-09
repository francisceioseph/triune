//! Loading TRIUNE program images into a machine (spec §9.5).
//!
//! The text format itself is parsed and written by [`tisa::image`]; this
//! module checks a parsed image against a particular RAM (entry point,
//! bounds, overlaps) and copies it in.

use core::fmt;

use tisa::Word;
pub use tisa::image::{HEADER, Image, ParseErrorKind, ParseImageError, Segment};

use crate::access::write_all;
use crate::bus::{Bus, Ram};
use crate::trap::Addr;

/// Why an image does not fit a machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// The entry address is not a multiple of 3, or not inside RAM.
    BadEntry(Word),
    /// A tryte lies outside RAM.
    OutsideRam(Word),
    /// Two segments write the same tryte.
    Overlap(Word),
    /// The entry or a tryte lies outside the region the image must fit
    /// (spec §9.9).
    OutsideRegion(Word),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::BadEntry(a) => write!(f, "entry {} is not a multiple of 3 inside RAM", Addr(a)),
            Self::OutsideRam(a) => write!(f, "data at {} is outside RAM", Addr(a)),
            Self::Overlap(a) => write!(f, "two segments write the tryte at {}", Addr(a)),
            Self::OutsideRegion(a) => write!(f, "{} is outside the image's region", Addr(a)),
        }
    }
}

impl std::error::Error for LoadError {}

/// Checks `image` against `ram` and copies its segments into it.
///
/// # Errors
///
/// Returns a [`LoadError`] if the entry point is invalid, a tryte lies
/// outside RAM, or two segments overlap. RAM is unchanged on error.
pub fn load(image: &Image, ram: &mut Ram) -> Result<(), LoadError> {
    let inside = |addr: i128| addr >= i128::from(ram.base()) && addr < ram.end();
    if !image.entry.is_aligned() || !inside(image.entry.into()) {
        return Err(LoadError::BadEntry(image.entry));
    }

    let mut spans: Vec<(i128, i128)> = Vec::new();
    for segment in image.segments.iter().filter(|s| !s.data.is_empty()) {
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

    for segment in &image.segments {
        write_all(ram, segment.start, &segment.data).expect("bounds checked above");
    }
    debug_assert!(ram.is_backed(image.entry));
    Ok(())
}

/// Checks that `image`, its entry and every tryte, lies in `start` …
/// `end` − 1, then loads it as [`load`] does (spec §9.9).
///
/// # Errors
///
/// Returns [`LoadError::OutsideRegion`], or an error of [`load`].
pub fn load_region(image: &Image, ram: &mut Ram, start: Word, end: Word) -> Result<(), LoadError> {
    let inside = |a: i128| a >= i128::from(start) && a < i128::from(end);
    if !inside(image.entry.into()) {
        return Err(LoadError::OutsideRegion(image.entry));
    }
    for segment in image.segments.iter().filter(|s| !s.data.is_empty()) {
        let first = i128::from(segment.start);
        let last = first + segment.data.len() as i128 - 1;
        if !inside(first) {
            return Err(LoadError::OutsideRegion(segment.start));
        }
        if !inside(last) {
            return Err(LoadError::OutsideRegion(Word::wrapping(end.into())));
        }
    }
    load(image, ram)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(v: i64) -> Word {
        Word::new(v.into()).unwrap()
    }

    #[test]
    fn load_checks_the_machine() {
        let ram = || Ram::new(w(19683), 19683);
        let try_load = |text: &str| load(&Image::parse(text).unwrap(), &mut ram());
        assert_eq!(
            try_load("TRIUNE-IMAGE 1\nentry 19684"),
            Err(LoadError::BadEntry(w(19684)))
        );
        assert_eq!(
            try_load("TRIUNE-IMAGE 1\nentry 0"),
            Err(LoadError::BadEntry(w(0)))
        );
        assert_eq!(
            try_load("TRIUNE-IMAGE 1\nentry 19683\nsegment 39363\nt 1 2 3 4"),
            Err(LoadError::OutsideRam(w(39366)))
        );
        assert_eq!(
            try_load("TRIUNE-IMAGE 1\nentry 19683\nsegment 19683\nw 1\nsegment 19685\nt 1"),
            Err(LoadError::Overlap(w(19685)))
        );
        let mut r = ram();
        let image = Image::parse("TRIUNE-IMAGE 1\nentry 19683\nsegment 19686\nt 7").unwrap();
        load(&image, &mut r).unwrap();
        assert_eq!(r.as_slice()[3].value(), 7);
    }
}
