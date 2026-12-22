//! Conversions between these numbers and those of the host: the binary formats of
//! IEEE 754, and integers. A compiler needs them for its constants (spec §11.7).
//! Each rounds once, from the exact value.

use super::text::{Natural, ratio};
use super::{Exact, F54, Format, Parts};

/// The number in `F54` for `v`: its value is cut.
#[must_use]
pub fn from_f64(v: f64) -> F54 {
    if v.is_nan() {
        return F54::NAN;
    }
    if v.is_infinite() {
        return F54::infinity(if v < 0.0 { -1 } else { 1 });
    }
    let bits = v.to_bits();
    let (field, fraction) = (bits >> 52 & 0x7ff, bits & ((1 << 52) - 1));
    // |v| = m × 2ᵉ.
    let (m, e) = if field == 0 {
        (fraction, -1074)
    } else {
        (fraction | 1 << 52, field as i32 - 1075)
    };
    if m == 0 {
        return F54::ZERO;
    }
    let (mut n, mut d) = (Natural::from(m), Natural::from(1));
    let doubled = if e < 0 { &mut d } else { &mut n };
    doubled.raise(2, e.unsigned_abs());
    let r = ratio(n, d).cut(Format::F54);
    if v < 0.0 { -r } else { r }
}

/// The nearest number to `x` of a binary format, with the even one of two that are
/// as near: its bits. `precision` counts the leading one, `least` is the exponent of
/// the smallest number, and `top` the exponent field of ∞.
fn to_bits(x: F54, precision: u32, least: i32, top: u64) -> u64 {
    let fraction = precision - 1;
    let infinity = top << fraction;
    // The sign is the bit above the exponent field.
    let sign = |negative: bool| u64::from(negative) * ((top + 1) << fraction);
    let (m, place) = match x.parts() {
        Parts::Nan => return infinity | 1 << (fraction - 1),
        Parts::Infinite(s) => return infinity | sign(s < 0),
        Parts::Finite(m, place) => (m, place),
    };
    if m == 0 || place < -1000 {
        return sign(m < 0);
    }
    if place > 1000 {
        return infinity | sign(m < 0);
    }
    let magnitude = m.unsigned_abs();
    let mut n = Natural::from(magnitude as u64 & 0xffff_ffff);
    let mut upper = Natural::from((magnitude >> 32) as u64);
    upper.raise(2, 32);
    n.add(&upper);
    let mut d = Natural::from(1);
    let scaled = if place < 0 { &mut d } else { &mut n };
    scaled.raise(3, place.unsigned_abs());
    // The exponent e with 2^(precision − 1) ≤ |x| / 2ᵉ < 2^precision, or the least.
    let mut e = (n.bits() as i32 - d.bits() as i32 - precision as i32).max(least);
    let (mut n, mut d) = (n, d);
    let doubled = if e < 0 { &mut n } else { &mut d };
    doubled.raise(2, e.unsigned_abs());
    // |x| / 2ᵉ is under 2^(precision + 1): one step may be missing.
    let mut limit = d.clone();
    limit.raise(2, precision);
    if n.at_least(&limit) {
        d.times(2, 0);
        e += 1;
    }
    let (q, rest) = n.divided(&d);
    let mut twice = rest;
    twice.times(2, 0);
    let up = twice.at_least(&d) && (twice != d || q & 1 == 1);
    let q = q + u64::from(up);
    // The leading one adds 1 to the exponent field, also when rounding made it.
    let field = (e - least) as u64;
    let bits = (field << fraction) + q;
    bits.min(infinity) | sign(m < 0)
}

/// The nearest `f64` to `x`.
#[must_use]
pub fn to_f64(x: F54) -> f64 {
    f64::from_bits(to_bits(x, 53, -1074, 0x7ff))
}

/// The nearest `f32` to `x`.
#[must_use]
pub fn to_f32(x: F54) -> f32 {
    f32::from_bits(to_bits(x, 24, -149, 0xff) as u32)
}

/// The integer `v` in `format`: exact, or cut. |v| is at most 2¹⁰⁰.
#[must_use]
pub fn from_integer(v: i128, format: Format) -> F54 {
    Exact::Small(v, 0).cut(format)
}

/// `x` without its fraction, or the nearest of ±2¹⁰⁰; `None` for a NaN.
#[must_use]
pub fn to_integer(x: F54) -> Option<i128> {
    const MOST: i128 = 1 << 100;
    Some(match x.parts() {
        Parts::Nan => return None,
        Parts::Infinite(s) => i128::from(s) * MOST,
        Parts::Finite(m, place) if place <= 0 => {
            if place < -60 {
                0
            } else {
                m / crate::ternary::pow3(place.unsigned_abs())
            }
        }
        // m has at most 46 trits, or 73 bits.
        Parts::Finite(m, place) => {
            let scaled = (place < 60)
                .then(|| m.checked_mul(crate::ternary::pow3(place as u32)))
                .flatten();
            scaled.map_or(m.signum() * MOST, |v| v.clamp(-MOST, MOST))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::real::parse;

    fn number(text: &str) -> F54 {
        match text.strip_prefix('-') {
            Some(rest) => -parse(rest, Format::F54).unwrap(),
            None => parse(text, Format::F54).unwrap(),
        }
    }

    /// A decimal text is read by the host and by [`parse`]. The `F54` holds more
    /// digits, and the numbers are not next to the middle of two binary ones.
    #[test]
    fn the_same_texts_give_the_same_numbers() {
        let texts = [
            "0",
            "1",
            "-1",
            "0.1",
            "0.5",
            "3.25",
            "1e22",
            "123456789.125",
            "6.02214076e23",
            "1.7976931348623157e308",
            "2.2250738585072014e-308",
            "4.9e-324",
            "3e-310",
            "2.4e-324",
            "2.5e-324",
            "-1e-300",
            "1e300",
            "3.4028235e38",
            "1e39",
            "1e-45",
            "7e-46",
            "7.1e-46",
            "1.1754942e-38",
            "16777217",
            "-9007199254740993.0001",
            "1e400",
            "1e-400",
        ];
        for text in texts {
            let x = number(text);
            assert_eq!(
                to_f64(x).to_bits(),
                text.parse::<f64>().unwrap().to_bits(),
                "{text}"
            );
            assert_eq!(
                to_f32(x).to_bits(),
                text.parse::<f32>().unwrap().to_bits(),
                "{text}"
            );
        }
        assert!(to_f64(F54::NAN).is_nan() && to_f32(F54::NAN).is_nan());
        assert_eq!(to_f64(-F54::INFINITY), f64::NEG_INFINITY);
    }

    /// A tie goes to the even one: 2⁵³ + 1 and 2⁵³ + 3.
    #[test]
    fn ties() {
        let two53 = 9_007_199_254_740_992_i128;
        for (v, near) in [(two53 + 1, two53), (two53 + 3, two53 + 4)] {
            assert_eq!(to_f64(from_integer(v, Format::F54)) as i128, near);
        }
        // 1/2 is between two numbers, and the one toward 0 is it.
        assert_eq!(from_f64(0.5), number("0.5"));
        assert_eq!(from_f64(-0.5), -number("0.5"));
    }

    /// An `F54` holds every `f64` closely enough to give it back.
    #[test]
    fn there_and_back() {
        let mut bits = 0x9e37_79b9_7f4a_7c15_u64;
        for _ in 0..3000 {
            bits = bits
                .wrapping_mul(0x5851_f42d_4c95_7f2d)
                .wrapping_add(0x1405_7b7e_f767_814f);
            let v = f64::from_bits(bits);
            if v.is_nan() {
                continue;
            }
            assert_eq!(to_f64(from_f64(v)).to_bits(), v.to_bits(), "{v:e}");
            let small = f32::from_bits((bits >> 32) as u32);
            if !small.is_nan() {
                assert_eq!(to_f32(from_f64(small.into())).to_bits(), small.to_bits());
            }
        }
        assert_eq!(
            from_f64(f64::from_bits(1)),
            number("4.940656458412465441765687928682213723651e-324")
        );
    }

    #[test]
    fn integers() {
        for v in [0, 1, -7, 1 << 62, -(1 << 63), (1 << 64) - 1] {
            assert_eq!(to_integer(from_integer(v, Format::F54)), Some(v));
        }
        assert_eq!(to_integer(number("7.9")), Some(7));
        assert_eq!(to_integer(number("-7.9")), Some(-7));
        assert_eq!(to_integer(number("1e-30")), Some(0));
        assert_eq!(to_integer(number("1e2000")), Some(1 << 100));
        assert_eq!(to_integer(-F54::INFINITY), Some(-(1 << 100)));
        assert_eq!(to_integer(F54::NAN), None);
    }
}
