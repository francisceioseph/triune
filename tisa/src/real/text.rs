//! Real numbers written in decimal and in balanced ternary, exactly rounded
//! (spec §10.2, §11.7).

use super::{Exact, F54, Format};

/// A natural number of any size, in 32 bits a limb, the lowest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Natural(Vec<u32>);

impl Natural {
    /// `self` × `by`ⁿ, for a `by` under 4.
    pub(super) fn raise(&mut self, by: u32, n: u32) {
        for _ in 0..n / 16 {
            self.times(by.pow(16), 0);
        }
        self.times(by.pow(n % 16), 0);
    }

    pub(super) fn add(&mut self, other: &Self) {
        let mut carry = 0;
        for i in 0..self.0.len().max(other.0.len()) {
            if i == self.0.len() {
                self.0.push(0);
            }
            carry += u64::from(self.0[i]) + u64::from(other.0.get(i).copied().unwrap_or(0));
            self.0[i] = carry as u32;
            carry >>= 32;
        }
        if carry != 0 {
            self.0.push(carry as u32);
        }
    }

    pub(super) fn bits(&self) -> usize {
        let top = self.0.last().map_or(32, |l| l.leading_zeros() as usize);
        (32 * self.0.len()).saturating_sub(top)
    }

    /// The quotient by `d`, which fits 64 bits, and the rest.
    pub(super) fn divided(mut self, d: &Self) -> (u64, Self) {
        let mut steps = vec![d.clone()];
        while self.at_least(&steps[steps.len() - 1]) {
            let mut twice = steps[steps.len() - 1].clone();
            twice.times(2, 0);
            steps.push(twice);
        }
        let mut q = 0;
        for step in steps.iter().rev() {
            q *= 2;
            if self.at_least(step) {
                self.less(step);
                q += 1;
            }
        }
        (q, self)
    }

    /// `self` × `by` + `plus`.
    pub(super) fn times(&mut self, by: u32, plus: u32) {
        let mut carry = u64::from(plus);
        for limb in &mut self.0 {
            carry += u64::from(*limb) * u64::from(by);
            *limb = carry as u32;
            carry >>= 32;
        }
        if carry != 0 {
            self.0.push(carry as u32);
        }
    }

    pub(super) fn at_least(&self, other: &Self) -> bool {
        // No limb at the top is 0.
        self.0.len().cmp(&other.0.len()).then_with(|| {
            let (a, b) = (self.0.iter().rev(), other.0.iter().rev());
            a.cmp(b)
        }) != core::cmp::Ordering::Less
    }

    /// `self` − `other`, which is not larger.
    fn less(&mut self, other: &Self) {
        let mut borrow = 0;
        for (i, limb) in self.0.iter_mut().enumerate() {
            let take = u64::from(other.0.get(i).copied().unwrap_or(0)) + borrow;
            let (left, under) = u64::from(*limb).overflowing_sub(take);
            *limb = left as u32;
            borrow = u64::from(under);
        }
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
    }
}

impl From<u64> for Natural {
    fn from(v: u64) -> Self {
        let mut limbs = vec![v as u32, (v >> 32) as u32];
        while limbs.last() == Some(&0) {
            limbs.pop();
        }
        Self(limbs)
    }
}

/// Trits of a quotient: more than any format has.
const TRITS: i32 = 60;

/// `n` / `d`, to nearest at a place below those of any format. Cutting it again
/// gives what one cut would.
pub(super) fn ratio(mut n: Natural, mut d: Natural) -> Exact {
    let mut place = 1 - TRITS;
    while n.at_least(&d) {
        d.times(3, 0);
        place += 1;
    }
    // Now n < d, and 3n is below d only if there was no step up.
    n.times(3, 0);
    place -= 1;
    while !n.at_least(&d) {
        n.times(3, 0);
        place -= 1;
    }
    let mut m = 0;
    for i in 0..=TRITS {
        let mut digit = 0;
        while n.at_least(&d) {
            n.less(&d);
            digit += 1;
        }
        if i == TRITS {
            // More than half of a unit is left: two thirds, or one third and more
            // than half of another.
            n.times(2, 0);
            let half = digit == 1 && n.at_least(&d) && n != d;
            m += i128::from(digit == 2 || half);
        } else {
            m = 3 * m + digit;
            n.times(3, 0);
        }
    }
    Exact::Small(m, place)
}

/// The digits before and after the point, and the exponent after one of `marks`.
fn split(text: &str, marks: [char; 2]) -> Option<(&str, &str, i32)> {
    let (digits, exponent) = match text.split_once(marks) {
        Some((digits, e)) => {
            let sign = if e.starts_with('-') { -1 } else { 1 };
            let e = e.strip_prefix(['+', '-']).unwrap_or(e);
            if e.is_empty() || !e.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            // Beyond any format, and with room to add the digits.
            (digits, sign * e.parse().unwrap_or(1 << 24).min(1 << 24))
        }
        None => (text, 0),
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    (whole.len() + fraction.len() > 0).then_some((whole, fraction, exponent))
}

/// The number in `format` that `text` stands for: `0.1`, `25`, `6.02e23` or, in
/// balanced ternary with an exponent of 3, `0t1.T` and `0t1p-3`. It has no sign.
#[must_use]
pub fn parse(text: &str, format: Format) -> Option<F54> {
    let text: String = text.chars().filter(|&c| c != '_').collect();
    if let Some(trits) = text.strip_prefix("0t") {
        let (whole, fraction, exponent) = split(trits, ['p', 'P'])?;
        // Trits that no format keeps are cut here already.
        let (mut m, mut place, mut kept) = (0, exponent, 0);
        for (i, c) in whole.chars().chain(fraction.chars()).enumerate() {
            let t = match c {
                'T' => -1,
                '0' => 0,
                '1' => 1,
                _ => return None,
            };
            if kept < TRITS {
                m = 3 * m + t;
                kept += i32::from(m != 0);
                place -= i32::from(i >= whole.len());
            } else {
                place += i32::from(i < whole.len());
            }
        }
        return Some(Exact::Small(m, place).cut(format));
    }
    let (whole, fraction, exponent) = split(&text, ['e', 'E'])?;
    let mut n = Natural(Vec::new());
    for c in whole.chars().chain(fraction.chars()) {
        n.times(10, c.to_digit(10)?);
    }
    if n.0.is_empty() {
        return Some(F54::ZERO);
    }
    let digits = whole.len() + fraction.len();
    let exponent = i64::from(exponent) - fraction.len() as i64;
    if exponent > 3000 {
        return Some(F54::INFINITY);
    }
    if exponent + (digits as i64) < -3000 {
        return Some(F54::ZERO);
    }
    let mut d = Natural(vec![1]);
    let scaled = if exponent < 0 { &mut d } else { &mut n };
    for _ in 0..exponent.abs() {
        scaled.times(10, 0);
    }
    Some(ratio(n, d).cut(format))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Word;
    use crate::real::{div, from_word};

    fn quotient(a: i32, b: i32, format: Format) -> F54 {
        let n = |v| from_word(Word::from(v), Format::F54);
        div(n(a), n(b), format)
    }

    #[test]
    fn decimals_are_quotients() {
        for format in [Format::F27, Format::F54] {
            for (text, a, b) in [
                ("0.1", 1, 10),
                ("0.5", 1, 2),
                ("1.5", 3, 2),
                (".25", 1, 4),
                ("3.", 3, 1),
                ("1_000", 1000, 1),
                ("125e-3", 1, 8),
                ("0.00007E+5", 7, 1),
                ("0t1.T", 2, 3),
                ("0t1p-3", 1, 27),
                ("0t1T0.01p+2", 55, 1),
                ("0", 0, 1),
            ] {
                let expected = quotient(a, b, format);
                assert_eq!(parse(text, format), Some(expected), "{text}");
            }
        }
        for text in ["", ".", "1e", "0t12", "0t", "1.2.3", "1e+-3", "x"] {
            assert_eq!(parse(text, Format::F54), None, "{text}");
        }
    }

    #[test]
    fn the_ends_of_the_range() {
        let parse = |text| parse(text, Format::F54).unwrap();
        assert_eq!(parse("1e2400"), F54::INFINITY);
        assert_eq!(parse("1e999999999999"), F54::INFINITY);
        assert_eq!(parse("1e-2400"), F54::ZERO);
        assert_eq!(parse("0t1p4920"), F54::INFINITY);
        assert_eq!(parse("0t1p-4965").integer(), 1);
        assert_eq!(parse("0t1p-4966"), F54::ZERO);
        let long = format!("0.{}1e2300", "0".repeat(2299));
        assert_eq!(parse(&long), parse("1"));
    }
}
