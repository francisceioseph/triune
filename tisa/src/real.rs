//! Real numbers in balanced ternary (`spec/13-ternary-reals.md`, ADR-0102).
//!
//! A number is one balanced integer: an exponent field above a fraction. Here it
//! is taken apart into `m` × 3ᵖ, an integer and the **place** of its lowest trit.
//! Every operation finds its exact result in that form, and [`Exact::cut`] makes a
//! number of it. The exact result of a division or a root has no end, so those two
//! find as many trits as the format holds, rounded to nearest, which is what
//! cutting does at a given place.
//!
//! Registers hold an [`F54`]; an `F27` is a [`Word`] in memory.

// The names of the formulas: numbers a, b and c are m × 3ᵖ, n × 3ᑫ and o × 3ʳ.
#![allow(clippy::many_single_char_names)]

mod binary;
mod text;

pub use binary::{from_f64, from_integer, to_f32, to_f64, to_integer};
pub use text::parse;

use core::cmp::Ordering;
use core::fmt;
use core::ops::Neg;

use crate::instruction::DivMode;
use crate::ternary::{Word, max_value, pow3, split, split_64};

/// Trits of a word.
const W: u32 = Word::TRITS;

/// A format of real numbers (spec §13.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// A word: 6 trits of exponent and 21 of fraction.
    F27,
    /// A doubleword: 9 trits of exponent and 45 of fraction.
    F54,
}

impl Format {
    /// Trits of the fraction, *F*.
    #[must_use]
    pub const fn fraction(self) -> u32 {
        match self {
            Self::F27 => 21,
            Self::F54 => 45,
        }
    }

    /// The exponent field of 1, the bias.
    #[must_use]
    pub const fn bias(self) -> i32 {
        match self {
            Self::F27 => 182,
            Self::F54 => 4921,
        }
    }

    /// The largest exponent field, that of ∞ and NaN.
    const fn top(self) -> i32 {
        match self {
            Self::F27 => 364,
            Self::F54 => 9841,
        }
    }

    /// Trits of a number with its leading one, *F* + 1.
    #[must_use]
    pub const fn precision(self) -> u32 {
        self.fraction() + 1
    }

    /// The value of trit t18 of an instruction (spec §13.5).
    #[must_use]
    pub const fn trit(self) -> i8 {
        match self {
            Self::F27 => 1,
            Self::F54 => 0,
        }
    }

    /// The suffix of an instruction: `.W` or `.D`.
    #[must_use]
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::F27 => ".W",
            Self::F54 => ".D",
        }
    }

    /// The least place: that of the lowest trit of the numbers next to 0.
    const fn least(self) -> i32 {
        1 - self.bias() - self.fraction() as i32
    }
}

/// A real number of a doubleword, as its integer (spec §13.1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct F54 {
    high: Word,
    low: Word,
}

/// ∞ of `F27`: the word above the largest number.
const INFINITY_27: i64 = (364 * pow3(21) - max_value(21)) as i64;
/// The fraction trits in the high word of an `F54`.
const HIGH_FRACTION: u32 = 45 - W;

/// What a number is, with NaN and ∞ apart.
#[derive(Clone, Copy)]
enum Parts {
    Nan,
    /// ∞ with its sign.
    Infinite(i8),
    /// *m* × 3ᵖ.
    Finite(i128, i32),
}

impl F54 {
    /// 0.
    pub const ZERO: Self = Self {
        high: Word::ZERO,
        low: Word::ZERO,
    };
    /// The NaN that operations give: the largest doubleword.
    pub const NAN: Self = Self {
        high: Word::MAX,
        low: Word::MAX,
    };
    /// ∞: 9841 × 3⁴⁵ less the largest fraction.
    pub const INFINITY: Self = {
        let high = 9841 * pow3(HIGH_FRACTION) - max_value(HIGH_FRACTION);
        Self {
            high: Word::wrapping(high),
            low: Word::MIN,
        }
    };

    /// The number whose integer is `high` × 3²⁷ + `low`.
    #[must_use]
    #[inline]
    pub const fn from_words(high: Word, low: Word) -> Self {
        Self { high, low }
    }

    /// The high and the low word of its integer.
    #[must_use]
    #[inline]
    pub const fn to_words(self) -> (Word, Word) {
        (self.high, self.low)
    }

    /// Its integer.
    #[must_use]
    pub fn integer(self) -> i128 {
        i128::from(self.high) * pow3(W) + i128::from(self.low)
    }

    /// The number of an integer of at most 54 trits.
    #[must_use]
    pub fn from_integer(v: i128) -> Option<Self> {
        let (high, low) = split(v, W);
        Some(Self {
            high: Word::new(high)?,
            low: Word::wrapping(low),
        })
    }

    /// The number of the `F27` in a word, always exact.
    #[must_use]
    pub fn from_f27(w: Word) -> Self {
        let v = w.value();
        if v.abs() > INFINITY_27 {
            return Self::NAN;
        }
        if v.abs() == INFINITY_27 {
            return Self::infinity(v.signum() as i8);
        }
        let (field, g) = split_64(v, 21);
        if field == 0 {
            return Exact::Small(g.into(), Format::F27.least()).cut(Format::F54);
        }
        // A number of the common kind keeps its trits: only the bias changes.
        let field = field + field.signum() * i64::from(4921 - 182);
        // The 21 trits of the fraction: 18 in the high word, 3 on top of the low.
        let (upper, lower) = split_64(g, 3);
        Self {
            high: Word::wrapping(i128::from(field) * pow3(HIGH_FRACTION) + i128::from(upper)),
            low: Word::wrapping(i128::from(lower) * pow3(W - 3)),
        }
    }

    /// The `F27` it is after a cut to that format.
    #[must_use]
    pub fn to_f27(self) -> Word {
        match self.parts() {
            Parts::Nan => Word::MAX,
            Parts::Infinite(s) => Word::wrapping(i128::from(i64::from(s) * INFINITY_27)),
            Parts::Finite(m, place) => match Exact::Small(m, place).fields(Format::F27) {
                Ok(v) => Word::wrapping(v),
                Err(s) => Word::wrapping(i128::from(i64::from(s) * INFINITY_27)),
            },
        }
    }

    /// `self` cut to `format`, as an `F54`.
    #[must_use]
    pub fn cut(self, format: Format) -> Self {
        match self.parts() {
            Parts::Nan => Self::NAN,
            Parts::Finite(m, place) if format == Format::F27 => {
                Exact::Small(m, place).cut(Format::F27)
            }
            _ => self,
        }
    }

    /// Whether it is a NaN: above ∞, or below −∞.
    #[must_use]
    pub fn is_nan(self) -> bool {
        self.order(Self::INFINITY) == Ordering::Greater
            || (-self).order(Self::INFINITY) == Ordering::Greater
    }

    fn infinity(sign: i8) -> Self {
        if sign < 0 {
            -Self::INFINITY
        } else {
            Self::INFINITY
        }
    }

    /// The order of the integers.
    fn order(self, other: Self) -> Ordering {
        (self.high, self.low).cmp(&(other.high, other.low))
    }

    fn parts(self) -> Parts {
        let (field, upper) = split_64(self.high.value(), HIGH_FRACTION);
        if field.abs() == 9841 {
            return if self == Self::INFINITY {
                Parts::Infinite(1)
            } else if -self == Self::INFINITY {
                Parts::Infinite(-1)
            } else if self.is_nan() {
                Parts::Nan
            } else {
                unreachable!("the exponent field 9841 is that of ∞ and NaN")
            };
        }
        let g = i128::from(upper) * pow3(W) + i128::from(self.low);
        if field == 0 {
            return Parts::Finite(g, Format::F54.least());
        }
        let m = i128::from(field.signum()) * pow3(45) + g;
        Parts::Finite(m, field.abs() as i32 - 4921 - 45)
    }
}

impl Neg for F54 {
    type Output = Self;

    fn neg(self) -> Self {
        Self {
            high: Word::wrapping(-i128::from(self.high)),
            low: Word::wrapping(-i128::from(self.low)),
        }
    }
}

impl fmt::Debug for F54 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "F54({}, {})", self.high, self.low)
    }
}

/// The trits of `v` up to its leading one: the least *n* with |v| ≤ (3ⁿ − 1)/2.
fn width(v: i128) -> u32 {
    let v = v.unsigned_abs();
    if v == 0 {
        return 0;
    }
    // 3ⁿ > 2|v| ≥ 2ᵇ, for b bits, and log₃ 2 = 0.6309…: so n is this or one more.
    let bits = 128 - v.leading_zeros();
    let n = bits * 6309 / 10000 + 1;
    n + u32::from(v > max_value(n).unsigned_abs())
}

/// An integer of up to 243 trits, in balanced words, the lowest first. An `FMA`
/// needs up to 185.
#[derive(Clone, Copy)]
struct Wide([i64; 9]);

impl Wide {
    /// The words with these sums in them, whose carries go up.
    fn carried(sums: [i128; 9]) -> Self {
        let mut out = [0; 9];
        let mut carry = 0;
        for (o, s) in out.iter_mut().zip(sums) {
            let (high, low) = split(s + carry, W);
            *o = low as i64;
            carry = high;
        }
        debug_assert_eq!(carry, 0, "too wide");
        Self(out)
    }

    fn new(v: i128) -> Self {
        let mut sums = [0; 9];
        sums[0] = v;
        Self::carried(sums)
    }

    /// The product of two integers of at most 54 trits.
    fn product(a: i128, b: i128) -> Self {
        let ((ah, al), (bh, bl)) = (split(a, W), split(b, W));
        let mut sums = [0; 9];
        sums[0] = al * bl;
        sums[1] = ah * bl + al * bh;
        sums[2] = ah * bh;
        Self::carried(sums)
    }

    fn shifted_up(self, trits: u32) -> Self {
        let (words, rest) = ((trits / W) as usize, trits % W);
        let mut sums = [0; 9];
        for (i, &w) in self.0.iter().enumerate() {
            if w != 0 {
                sums[i + words] = i128::from(w) * pow3(rest);
            }
        }
        Self::carried(sums)
    }

    fn plus(self, other: Self) -> Self {
        let mut sums = [0; 9];
        for (s, (a, b)) in sums.iter_mut().zip(self.0.into_iter().zip(other.0)) {
            *s = i128::from(a) + i128::from(b);
        }
        Self::carried(sums)
    }

    fn width(&self) -> u32 {
        (0..9)
            .rev()
            .find(|&i| self.0[i] != 0)
            .map_or(0, |i| i as u32 * W + width(self.0[i].into()))
    }

    /// Without its low `trits`; what is left has at most 54.
    fn dropped(&self, trits: u32) -> i128 {
        let (words, rest) = ((trits / W) as usize, trits % W);
        let at = |i: usize| i128::from(self.0.get(words + i).copied().unwrap_or(0));
        let (first, _) = split(at(0), rest);
        first + (at(1) + at(2) * pow3(W)) * pow3(W - rest)
    }
}

/// An exact result: an integer and the place of its lowest trit.
enum Exact {
    Small(i128, i32),
    Large(Wide, i32),
}

impl Exact {
    /// The integer of the number in `format` that is left after a cut (spec §13.2),
    /// or the sign of the ∞ that it is.
    fn fields(&self, format: Format) -> Result<i128, i8> {
        let precision = format.precision();
        let (width, place) = match self {
            Self::Small(m, place) => (width(*m), *place),
            Self::Large(m, place) => (m.width(), *place),
        };
        if width == 0 {
            return Ok(0);
        }
        // The place of the lowest trit that stays: under the leading one, or the
        // least of the format.
        let lowest = (place + width as i32 - precision as i32).max(format.least());
        if lowest > place + width as i32 {
            return Ok(0);
        }
        let m = if lowest > place {
            let n = (lowest - place) as u32;
            match self {
                Self::Small(m, _) => split(*m, n).0,
                Self::Large(m, _) => m.dropped(n),
            }
        } else {
            let m = match self {
                Self::Small(m, _) => *m,
                Self::Large(m, _) => m.dropped(0),
            };
            m * pow3((place - lowest) as u32)
        };
        let field = lowest + format.bias() + format.fraction() as i32;
        let sign = m.signum();
        if field >= format.top() {
            return Err(sign as i8);
        }
        Ok(m + sign * i128::from(field - 1) * pow3(format.fraction()))
    }

    /// The number in `format` that is left after a cut.
    fn cut(&self, format: Format) -> F54 {
        match (self.fields(format), format) {
            (Err(sign), _) => F54::infinity(sign),
            (Ok(v), Format::F54) => F54::from_integer(v).expect("fits a doubleword"),
            (Ok(v), Format::F27) => F54::from_f27(Word::wrapping(v)),
        }
    }
}

/// The larger power of 3 by which [`add`] shifts a number of 46 trits in 128 bits.
const ROOM: i32 = 33;

/// `a` + `b` (spec §13.3).
#[must_use]
pub fn add(a: F54, b: F54, format: Format) -> F54 {
    match (a.parts(), b.parts()) {
        (Parts::Nan, _) | (_, Parts::Nan) => F54::NAN,
        (Parts::Infinite(s), Parts::Infinite(t)) if s != t => F54::NAN,
        (Parts::Infinite(s), _) | (_, Parts::Infinite(s)) => F54::infinity(s),
        (Parts::Finite(m, p), Parts::Finite(n, q)) => {
            let ((m, p), (n, q)) = if p >= q {
                ((m, p), (n, q))
            } else {
                ((n, q), (m, p))
            };
            if m != 0 && n != 0 && p - q > ROOM {
                return sum(Wide::new(m), p, Wide::new(n), q).cut(format);
            }
            if m == 0 {
                return Exact::Small(n, q).cut(format);
            }
            if n == 0 {
                return Exact::Small(m, p).cut(format);
            }
            Exact::Small(m * pow3((p - q) as u32) + n, q).cut(format)
        }
    }
}

/// *a* × 3ᵖ + *b* × 3ᑫ, neither of which is 0, without the trits that no cut keeps.
fn sum(a: Wide, p: i32, b: Wide, q: i32) -> Exact {
    let top = |w: &Wide, place: i32| place + w.width() as i32;
    let ((a, p), (b, q)) = if top(&a, p) >= top(&b, q) {
        ((a, p), (b, q))
    } else {
        ((b, q), (a, p))
    };
    // If b is all below the lowest trit of a, the trits of the sum are those of a
    // and then those of b. So b matters only if some of it is not cut.
    if top(&b, q) <= p && top(&b, q) <= top(&a, p) - Format::F54.precision() as i32 {
        return Exact::Large(a, p);
    }
    let place = p.min(q);
    let sum = a
        .shifted_up((p - place) as u32)
        .plus(b.shifted_up((q - place) as u32));
    Exact::Large(sum, place)
}

/// `a` − `b`.
#[must_use]
pub fn sub(a: F54, b: F54, format: Format) -> F54 {
    add(a, -b, format)
}

/// `a` × `b`.
#[must_use]
pub fn mul(a: F54, b: F54, format: Format) -> F54 {
    match (a.parts(), b.parts()) {
        (Parts::Finite(m, p), Parts::Finite(n, q)) => {
            Exact::Large(Wide::product(m, n), p + q).cut(format)
        }
        (x, y) => infinite_product(x, y),
    }
}

/// The sign of a number: −1, 0 or 1.
fn sign(x: Parts) -> i8 {
    match x {
        Parts::Nan => 0,
        Parts::Infinite(s) => s,
        Parts::Finite(m, _) => m.signum() as i8,
    }
}

/// The product when a factor is ∞ or NaN.
fn infinite_product(x: Parts, y: Parts) -> F54 {
    // 0 × ∞ is as little a number as NaN is.
    match sign(x) * sign(y) {
        0 => F54::NAN,
        s => F54::infinity(s),
    }
}

/// `a` × `b` + `c`, cut once.
#[must_use]
pub fn fma(a: F54, b: F54, c: F54, format: Format) -> F54 {
    match (a.parts(), b.parts(), c.parts()) {
        (Parts::Finite(m, p), Parts::Finite(n, q), Parts::Finite(o, r)) => {
            if m == 0 || n == 0 {
                return Exact::Small(o, r).cut(format);
            }
            let product = Wide::product(m, n);
            if o == 0 {
                return Exact::Large(product, p + q).cut(format);
            }
            sum(product, p + q, Wide::new(o), r).cut(format)
        }
        (Parts::Finite(..), Parts::Finite(..), z) => match z {
            Parts::Infinite(s) => F54::infinity(s),
            _ => F54::NAN,
        },
        (x, y, _) => add(infinite_product(x, y), c, format),
    }
}

/// `a` × 3ˢ / `b` rounded to nearest, and to the lower of two as near; `a` ≥ 0 and
/// `b` > 0, both of at most 46 trits. The quotient has at most 47.
fn quotient(a: i128, b: i128, s: i32) -> i128 {
    let (mut q, mut r) = (a / b, a % b);
    if s < 0 {
        // Only for a result below the numbers with all their trits.
        let (whole, unit) = (q, pow3(-s as u32));
        q = whole / unit;
        let rest = whole % unit;
        // (rest + r / b) / unit against 1/2; unit is odd.
        let twice = 2 * rest;
        return q + i128::from(twice > unit || (twice == unit - 1 && 2 * r > b));
    }
    let mut left = s;
    while left > 0 {
        let n = left.min(ROOM);
        r *= pow3(n as u32);
        q = q * pow3(n as u32) + r / b;
        r %= b;
        left -= n;
    }
    q + i128::from(2 * r > b)
}

/// `a` / `b`. A result halfway between two numbers goes toward 0.
#[must_use]
pub fn div(a: F54, b: F54, format: Format) -> F54 {
    match (a.parts(), b.parts()) {
        (Parts::Nan, _) | (_, Parts::Nan) | (Parts::Infinite(_), Parts::Infinite(_)) => F54::NAN,
        (Parts::Infinite(s), y) => F54::infinity(if sign(y) < 0 { -s } else { s }),
        (Parts::Finite(m, _), Parts::Finite(0, _)) if m != 0 => F54::infinity(m.signum() as i8),
        (_, Parts::Finite(0, _)) => F54::NAN,
        (_, Parts::Infinite(_)) | (Parts::Finite(0, _), _) => F54::ZERO,
        (Parts::Finite(m, p), Parts::Finite(n, q)) => {
            let sign = m.signum() * n.signum();
            let (m, n) = (m.abs(), n.abs());
            let precision = format.precision();
            // m × 3ˢ / n has as many trits as the format, or one more or less.
            let mut s = precision as i32 - (width(m) as i32 - width(n) as i32) - 1;
            let mut value = quotient(m, n, s);
            while value > max_value(precision) {
                s -= 1;
                value = quotient(m, n, s);
            }
            while value <= max_value(precision - 1) {
                s += 1;
                value = quotient(m, n, s);
            }
            let least = format.least();
            if p - q - s < least {
                s = p - q - least;
                if s < -(precision as i32) - 1 {
                    return F54::ZERO;
                }
                value = quotient(m, n, s);
            }
            Exact::Small(sign * value, p - q - s).cut(format)
        }
    }
}

/// √`a`.
#[must_use]
pub fn sqrt(a: F54, format: Format) -> F54 {
    match a.parts() {
        Parts::Finite(0, _) => F54::ZERO,
        Parts::Infinite(1) => F54::INFINITY,
        Parts::Finite(m, p) if m > 0 => {
            // An even place, and then a pair of 0s for each trit of the root.
            let (mut m, mut p) = if p % 2 == 0 { (m, p) } else { (3 * m, p - 1) };
            let mut root = m.isqrt();
            let mut rest = m - root * root;
            // Enough trits that the leading one does not matter: the root is then
            // cut again, and cutting twice is cutting once.
            m = max_value(Format::F54.precision() + 1);
            while root <= m {
                rest *= 9;
                p -= 2;
                root *= 3;
                while rest > 2 * root {
                    rest -= 2 * root + 1;
                    root += 1;
                }
            }
            // The nearest: no root is halfway.
            root += i128::from(rest > root);
            Exact::Small(root, p / 2).cut(format)
        }
        _ => F54::NAN,
    }
}

/// The order of two numbers: −1, 0, 1, or 2 if one is a NaN (`FCMP`).
#[must_use]
pub fn compare(a: F54, b: F54) -> Word {
    if a.is_nan() || b.is_nan() {
        return Word::from(2);
    }
    Word::from(a.order(b) as i32)
}

/// The integer `v` as a number (`WTOF`).
#[must_use]
pub fn from_word(v: Word, format: Format) -> F54 {
    Exact::Small(v.into(), 0).cut(format)
}

/// A number as an integer (`FTOW`): the nearest word that there is, and the largest
/// for a NaN.
#[must_use]
pub fn to_word(a: F54, mode: DivMode) -> Word {
    let (m, place) = match a.parts() {
        Parts::Nan | Parts::Infinite(1) => return Word::MAX,
        Parts::Infinite(_) => return Word::MIN,
        Parts::Finite(m, place) => (m, place),
    };
    if m == 0 {
        return Word::ZERO;
    }
    let v = if place + width(m) as i32 > W as i32 + 1 {
        return if m > 0 { Word::MAX } else { Word::MIN };
    } else if place >= 0 {
        m * pow3(place as u32)
    } else if place < -60 {
        // Less than 1/2, since m has at most 46 trits.
        -i128::from(mode == DivMode::Floor && m < 0)
    } else {
        let unit = pow3(-place as u32);
        match mode {
            DivMode::Truncate => m / unit,
            DivMode::Floor => m.div_euclid(unit),
            DivMode::Nearest => split(m, -place as u32).0,
        }
    };
    Word::wrapping(v.clamp(Word::MIN.into(), Word::MAX.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(v: i32) -> F54 {
        from_word(Word::from(v), Format::F54)
    }

    /// The words that spec §13.1 names.
    #[test]
    fn the_words_of_the_specification() {
        let f27 = |s: &str| F54::from_f27(s.parse().unwrap());
        assert_eq!(f27("0h7S0000000"), n(1));
        assert_eq!(f27("0hDDLLLLLLL"), F54::INFINITY);
        assert_eq!(f27("0hDDDDDDDDD"), F54::NAN);
        assert_eq!(F54::INFINITY.to_f27(), "0hDDLLLLLLL".parse().unwrap());
        // The largest number of each format is the integer below ∞.
        let last = F54::from_integer(F54::INFINITY.integer() - 1).unwrap();
        assert_eq!(add(last, last, Format::F54), F54::INFINITY);
        assert_eq!(add(last, F54::ZERO, Format::F54), last);
        assert_eq!(last.to_f27(), F54::INFINITY.to_f27());
    }

    /// Every word near the edges goes to an `F54` and back.
    #[test]
    fn a_word_survives_the_register() {
        for start in [0, INFINITY_27 - 500, 182 * 10_460_353_203, 5_230_176_601] {
            for v in (start - 500..start + 500).filter(|v| v.abs() <= INFINITY_27) {
                let w = Word::new(v.into()).unwrap();
                assert_eq!(F54::from_f27(w).to_f27(), w, "{v}");
            }
        }
    }

    #[test]
    fn the_width_of_an_integer() {
        for n in 0..79 {
            assert_eq!(width(max_value(n)), n);
            assert_eq!(width(-max_value(n) - 1), n + 1);
        }
    }

    #[test]
    fn halves_go_toward_zero() {
        let half = div(n(1), n(2), Format::F54);
        // 1/2 is 0.111…: twice what is left of it is 1 again, after the cut.
        assert_eq!(add(half, half, Format::F54), n(1));
        assert_eq!(compare(half, sub(n(1), half, Format::F54)), Word::from(-1));
        assert_eq!(div(n(-1), n(2), Format::F54), -half);
        assert_eq!(
            to_word(div(n(7), n(2), Format::F54), DivMode::Nearest),
            Word::from(3)
        );
    }

    #[test]
    fn no_number() {
        let (inf, nan) = (F54::INFINITY, F54::NAN);
        let f = Format::F54;
        assert_eq!(div(n(1), n(0), f), inf);
        assert_eq!(div(n(-1), n(0), f), -inf);
        assert_eq!(div(n(0), n(0), f), nan);
        assert_eq!(sub(inf, inf, f), nan);
        assert_eq!(mul(inf, n(0), f), nan);
        assert_eq!(fma(inf, n(1), -inf, f), nan);
        assert_eq!(sqrt(n(-1), f), nan);
        assert_eq!(sqrt(n(9), f), n(3));
        assert_eq!(compare(nan, nan), Word::from(2));
        assert_eq!(compare(-nan, n(0)), Word::from(2));
        assert_eq!(compare(-inf, inf), Word::from(-1));
        assert_eq!(to_word(nan, DivMode::Truncate), Word::MAX);
        assert_eq!(to_word(-inf, DivMode::Floor), Word::MIN);
    }
}
