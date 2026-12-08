//! Textual notation for numbers (spec §1.4): decimal, balanced-ternary `0t`
//! literals and heptavintimal `0h` literals.

use core::fmt;
use core::str::FromStr;

use crate::ternary::{Tryte, Word};

/// Why a numeric literal could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// There are no digits.
    Empty,
    /// A character is not a digit of the literal's notation.
    InvalidDigit(char),
    /// The value does not fit the destination type.
    OutOfRange,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("no digits"),
            Self::InvalidDigit(c) => write!(f, "invalid digit {c:?}"),
            Self::OutOfRange => f.write_str("value out of range"),
        }
    }
}

impl std::error::Error for ParseError {}

/// The value of a heptavintimal digit (spec §1.4), in either case.
#[must_use]
pub fn hept_digit_value(c: char) -> Option<i8> {
    const NEGATIVE: &str = "ZYXWVUSRQPNML";
    let c = c.to_ascii_uppercase();
    match c {
        '0'..='9' => Some(c as i8 - b'0' as i8),
        'A'..='D' => Some(c as i8 - b'A' as i8 + 10),
        _ => NEGATIVE
            .find(c)
            // `find` returns a byte offset below 13 in an ASCII string.
            .map(|i| -(i as i8) - 1),
    }
}

/// The upper-case heptavintimal digit for `d` in −13 … +13.
///
/// # Panics
///
/// Panics if `d` is out of range.
#[must_use]
pub fn hept_digit(d: i8) -> char {
    const DIGITS: &[u8; 27] = b"LMNPQRSUVWXYZ0123456789ABCD";
    assert!((-13..=13).contains(&d), "heptavintimal digit out of range");
    DIGITS[(d + 13) as usize] as char
}

/// Reads an integer in any notation of spec §1.4.
///
/// - `0t` followed by `T`, `0`, `1` and optional `_` separators;
/// - `0h` followed by heptavintimal digits in either case;
/// - otherwise decimal, with an optional leading `-` or `+`.
///
/// # Errors
///
/// Returns a [`ParseError`] if the text is not a literal, or if its value does
/// not fit an `i128`.
pub fn parse_int(s: &str) -> Result<i128, ParseError> {
    if let Some(digits) = s.strip_prefix("0t") {
        accumulate(digits, 3, |c| match c {
            '_' => Ok(None),
            c => crate::ternary::Trit::from_symbol(c)
                .map(|t| Some(i128::from(t.value())))
                .ok_or(ParseError::InvalidDigit(c)),
        })
    } else if let Some(digits) = s.strip_prefix("0h") {
        accumulate(digits, 27, |c| {
            hept_digit_value(c)
                .map(|d| Some(i128::from(d)))
                .ok_or(ParseError::InvalidDigit(c))
        })
    } else {
        let (negative, digits) = match s.as_bytes().first() {
            Some(b'-') => (true, &s[1..]),
            Some(b'+') => (false, &s[1..]),
            _ => (false, s),
        };
        let magnitude = accumulate(digits, 10, |c| {
            c.to_digit(10)
                .map(|d| Some(i128::from(d)))
                .ok_or(ParseError::InvalidDigit(c))
        })?;
        Ok(if negative { -magnitude } else { magnitude })
    }
}

/// Horner's rule over `digits`; `digit` returns `None` for separators.
fn accumulate(
    digits: &str,
    base: i128,
    digit: impl Fn(char) -> Result<Option<i128>, ParseError>,
) -> Result<i128, ParseError> {
    let mut value: i128 = 0;
    let mut any = false;
    for c in digits.chars() {
        if let Some(d) = digit(c)? {
            any = true;
            value = value
                .checked_mul(base)
                .and_then(|v| v.checked_add(d))
                .ok_or(ParseError::OutOfRange)?;
        }
    }
    if any {
        Ok(value)
    } else {
        Err(ParseError::Empty)
    }
}

impl FromStr for Word {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(parse_int(s)?).ok_or(ParseError::OutOfRange)
    }
}

impl FromStr for Tryte {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(parse_int(s)?).ok_or(ParseError::OutOfRange)
    }
}

/// Balanced digits of `v` in base 3 or 27, least significant first.
fn balanced_digits(mut v: i128, base: i128) -> Vec<i8> {
    let mut digits = Vec::new();
    while v != 0 {
        let mut d = v.rem_euclid(base);
        if d > base / 2 {
            d -= base;
        }
        // |d| ≤ 13.
        digits.push(d as i8);
        v = (v - d) / base;
    }
    digits
}

/// Displays an integer as a `0t` literal, optionally padded to a number of trits.
///
/// ```
/// use tisa::notation::Ternary;
/// assert_eq!(Ternary::new(6).to_string(), "0t1T0");
/// assert_eq!(Ternary::padded(6, 6).to_string(), "0t0001T0");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ternary {
    value: i128,
    width: usize,
}

impl Ternary {
    /// The literal of `value`, with as few trits as possible.
    #[must_use]
    pub fn new(value: impl Into<i128>) -> Self {
        Self::padded(value, 1)
    }

    /// The literal of `value`, padded with `0` to at least `width` trits.
    #[must_use]
    pub fn padded(value: impl Into<i128>, width: usize) -> Self {
        Self {
            value: value.into(),
            width,
        }
    }
}

impl fmt::Display for Ternary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut digits = balanced_digits(self.value, 3);
        digits.resize(digits.len().max(self.width), 0);
        f.write_str("0t")?;
        for d in digits.iter().rev() {
            let symbol = match d {
                -1 => 'T',
                0 => '0',
                _ => '1',
            };
            write!(f, "{symbol}")?;
        }
        Ok(())
    }
}

/// Displays an integer as a `0h` (heptavintimal) literal, upper case.
///
/// ```
/// use tisa::notation::Hept;
/// assert_eq!(Hept(25).to_string(), "0h1Y");
/// assert_eq!(Hept(-26).to_string(), "0hZ1");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hept(pub i128);

impl fmt::Display for Hept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut digits = balanced_digits(self.0, 27);
        if digits.is_empty() {
            digits.push(0);
        }
        f.write_str("0h")?;
        for d in digits.iter().rev() {
            write!(f, "{}", hept_digit(*d))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_notation() {
        assert_eq!(parse_int("0t1T0"), Ok(6));
        assert_eq!(
            parse_int("0t1T0_10T_001"),
            Ok(parse_int("0t1T010T001").unwrap())
        );
        assert_eq!(parse_int("0h1Y"), Ok(25));
        assert_eq!(parse_int("0h1y"), Ok(25));
        assert_eq!(parse_int("0h1000"), Ok(19683));
        assert_eq!(parse_int("0hZ1"), Ok(-26));
        assert_eq!(parse_int("-42"), Ok(-42));
        assert_eq!(parse_int("+42"), Ok(42));
    }

    #[test]
    fn rejects_bad_literals() {
        assert_eq!(parse_int(""), Err(ParseError::Empty));
        assert_eq!(parse_int("0t"), Err(ParseError::Empty));
        assert_eq!(parse_int("0t12"), Err(ParseError::InvalidDigit('2')));
        assert_eq!(parse_int("0hT"), Err(ParseError::InvalidDigit('T')));
        assert_eq!(parse_int("0hO"), Err(ParseError::InvalidDigit('O')));
        assert_eq!(parse_int("12a"), Err(ParseError::InvalidDigit('a')));
        assert_eq!("9842".parse::<Tryte>(), Err(ParseError::OutOfRange));
    }

    #[test]
    fn digit_table_is_a_bijection() {
        for d in -13..=13 {
            assert_eq!(hept_digit_value(hept_digit(d)), Some(d));
        }
    }

    #[test]
    fn formatting_round_trips() {
        for v in [-100_000, -26, -1, 0, 1, 25, 19683, 3_812_798_742_493] {
            assert_eq!(parse_int(&Hept(v).to_string()), Ok(v));
            assert_eq!(parse_int(&Ternary::new(v).to_string()), Ok(v));
        }
        assert_eq!(Hept(0).to_string(), "0h0");
        assert_eq!(Ternary::new(0).to_string(), "0t0");
    }
}
