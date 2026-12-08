//! Exact balanced-ternary integers stored as vectors of trits.
//!
//! Every operation here works one trit at a time, the way the foundations
//! chapter describes them, and none of them overflows: a sum or a product is
//! as long as it needs to be. Wrapping to *n* trits is then just keeping the
//! low *n* trits ([`Trits::low`]), and the high part of a value is what the
//! low trits leave ([`Trits::high`]). That is the point of the model: TVM
//! computes on host integers and wraps with remainders; this module never
//! does, so the two can check each other.
//!
//! Host integers appear only at the edges: to convert a [`Word`] in and out,
//! and to turn a trit count or an address offset into an index.

use core::cmp::Ordering;

use tisa::ternary::{Trit, Tryte, Word};

use Trit::{Neg as T, Pos as P, Zero as O};

/// An exact balanced-ternary integer: its trits, least significant first.
///
/// The vector never ends in a `0` trit, so each integer has exactly one
/// representation and the derived equality is equality of values. Zero is
/// the empty vector.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Trits(Vec<Trit>);

/// The sum of three trits as a trit and a carry: `a + b + c = sum + 3 × carry`
/// (foundations §1.7). This table is the only addition the model knows.
#[must_use]
pub const fn full_add(a: Trit, b: Trit, c: Trit) -> (Trit, Trit) {
    // The sum ranges over −3 … 3; each case is one row of the adder's table.
    match a as i8 + b as i8 + c as i8 {
        -3 => (O, T),
        -2 => (P, T),
        -1 => (T, O),
        0 => (O, O),
        1 => (P, O),
        2 => (T, P),
        3 => (O, P),
        _ => unreachable!(),
    }
}

impl Trits {
    /// Zero.
    pub const ZERO: Self = Self(Vec::new());

    /// The integer whose trits, least significant first, are `trits`.
    #[must_use]
    pub fn new(mut trits: Vec<Trit>) -> Self {
        while trits.last() == Some(&O) {
            trits.pop();
        }
        Self(trits)
    }

    /// One.
    #[must_use]
    pub fn one() -> Self {
        Self(vec![P])
    }

    /// The trits of a word, by the conversion of foundations §1.4: divide by
    /// 3 repeatedly, and turn a remainder of 2 into `T` with a carry. It is
    /// independent of [`Word::to_trits`], so the two check each other.
    #[must_use]
    pub fn from_word(w: Word) -> Self {
        let mut n = w.value();
        let mut trits = Vec::with_capacity(27);
        while n != 0 {
            let r = n.rem_euclid(3);
            if r == 2 {
                trits.push(T);
                n = (n + 1) / 3;
            } else {
                trits.push(if r == 1 { P } else { O });
                n = (n - r) / 3;
            }
        }
        Self(trits)
    }

    /// The trits of a tryte.
    #[must_use]
    pub fn from_tryte(t: Tryte) -> Self {
        Self::from_word(t.into())
    }

    /// The word with these trits, if there are at most 27.
    #[must_use]
    pub fn to_word(&self) -> Option<Word> {
        (self.0.len() <= 27).then(|| Word::from_trits(&self.padded()))
    }

    /// The tryte with these trits, if there are at most 9.
    #[must_use]
    pub fn to_tryte(&self) -> Option<Tryte> {
        let w = self.to_word().filter(|_| self.0.len() <= 9)?;
        Tryte::new(w.into())
    }

    /// The value as a host integer. Used only for counts and indices, and by
    /// tests; the arithmetic never needs it.
    ///
    /// # Panics
    ///
    /// Panics beyond 79 trits, which no caller produces.
    #[must_use]
    pub fn to_i128(&self) -> i128 {
        assert!(self.0.len() <= 79, "too long for i128");
        self.0
            .iter()
            .rev()
            .fold(0, |acc, &t| acc * 3 + i128::from(t as i8))
    }

    /// The low 27 trits, padded with `0`.
    fn padded(&self) -> [Trit; 27] {
        let mut out = [O; 27];
        for (i, t) in out.iter_mut().enumerate() {
            *t = self.trit(i);
        }
        out
    }

    /// Trit `i`; every trit above the most significant non-zero one is `0`.
    #[must_use]
    pub fn trit(&self, i: usize) -> Trit {
        self.0.get(i).copied().unwrap_or(O)
    }

    /// The number of trits up to the most significant non-zero one.
    #[must_use]
    pub fn width(&self) -> usize {
        self.0.len()
    }

    /// Whether the value is zero.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.0.is_empty()
    }

    /// The sign: the most significant non-zero trit (foundations §1.5). No
    /// sign bit is needed, and none exists.
    #[must_use]
    pub fn sign(&self) -> Trit {
        self.0.last().copied().unwrap_or(O)
    }

    /// The negation: every trit inverted (foundations §1.5).
    #[must_use]
    pub fn neg(&self) -> Self {
        Self(self.0.iter().map(|&t| -t).collect())
    }

    /// The absolute value.
    #[must_use]
    pub fn abs(&self) -> Self {
        if self.sign() == T {
            self.neg()
        } else {
            self.clone()
        }
    }

    /// Multiplication by a single trit.
    #[must_use]
    pub fn scale(&self, t: Trit) -> Self {
        match t {
            T => self.neg(),
            O => Self::ZERO,
            P => self.clone(),
        }
    }

    /// The exact sum, by ripple-carry addition through [`full_add`].
    #[must_use]
    pub fn add(&self, other: &Self) -> Self {
        let n = self.width().max(other.width());
        let mut out = Vec::with_capacity(n + 1);
        let mut carry = O;
        for i in 0..n {
            let (sum, c) = full_add(self.trit(i), other.trit(i), carry);
            out.push(sum);
            carry = c;
        }
        out.push(carry);
        Self::new(out)
    }

    /// The exact difference: addition of the negation.
    #[must_use]
    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.neg())
    }

    /// The exact product, as the sum of one partial product per trit of
    /// `other`: `self`, `0` or `−self`, shifted into place (foundations §1.8).
    #[must_use]
    pub fn mul(&self, other: &Self) -> Self {
        other
            .0
            .iter()
            .enumerate()
            .fold(Self::ZERO, |acc, (i, &t)| acc.add(&self.scale(t).shl(i)))
    }

    /// The sign of `self − other`, which is exact and never wraps. Found
    /// without subtracting: scanning from the most significant trit, the first
    /// position where the two differ decides (foundations §1.6).
    #[must_use]
    pub fn compare(&self, other: &Self) -> Trit {
        let n = self.width().max(other.width());
        (0..n)
            .rev()
            .map(|i| (self.trit(i), other.trit(i)))
            .find(|(a, b)| a != b)
            .map_or(O, |(a, b)| if a > b { P } else { T })
    }

    /// `self` × 3ᵏ: the trits move up and `0`s enter at the bottom.
    #[must_use]
    pub fn shl(&self, k: usize) -> Self {
        if self.is_zero() {
            return Self::ZERO;
        }
        let mut out = vec![O; k];
        out.extend_from_slice(&self.0);
        Self(out)
    }

    /// The value without its low `k` trits. That is the high part of a split
    /// at trit `k`, and the quotient by 3ᵏ rounded to nearest (foundations §1.9).
    #[must_use]
    pub fn high(&self, k: usize) -> Self {
        Self::new(self.0.iter().skip(k).copied().collect())
    }

    /// The low `n` trits: the value wrapped to `n` trits, wrapₙ of spec §1.3.
    #[must_use]
    pub fn low(&self, n: usize) -> Self {
        Self::new(self.0.iter().take(n).copied().collect())
    }

    /// `f` applied to each pair of trits `0 … n − 1`: `tritwise` of spec §5.1.
    #[must_use]
    pub fn tritwise(&self, other: &Self, n: usize, f: impl Fn(Trit, Trit) -> Trit) -> Self {
        Self::new((0..n).map(|i| f(self.trit(i), other.trit(i))).collect())
    }

    /// Concatenation: `self` in the low trits and `upper` above its `n` trits.
    /// Three trytes form a word this way (spec §3.2).
    #[must_use]
    pub fn concat(&self, n: usize, upper: &Self) -> Self {
        assert!(self.width() <= n, "the low part must fit {n} trits");
        self.add(&upper.shl(n))
    }
}

impl PartialOrd for Trits {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Ordering by value, decided by the sign of the difference.
impl Ord for Trits {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.compare(other) {
            T => Ordering::Less,
            O => Ordering::Equal,
            P => Ordering::Greater,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(v: i64) -> Trits {
        Trits::from_word(Word::new(v.into()).unwrap())
    }

    #[test]
    fn full_adder_is_correct() {
        for a in [T, O, P] {
            for b in [T, O, P] {
                for c in [T, O, P] {
                    let (s, carry) = full_add(a, b, c);
                    assert_eq!(
                        s as i8 + 3 * carry as i8,
                        a as i8 + b as i8 + c as i8,
                        "{a}{b}{c}"
                    );
                }
            }
        }
    }

    #[test]
    fn arithmetic_on_small_values() {
        for a in -40..=40 {
            for b in -40..=40 {
                let (x, y) = (t(a), t(b));
                assert_eq!(x.add(&y).to_i128(), i128::from(a + b));
                assert_eq!(x.sub(&y).to_i128(), i128::from(a - b));
                assert_eq!(x.mul(&y).to_i128(), i128::from(a * b));
                assert_eq!(x.compare(&y) as i8, (a.cmp(&b) as i8));
            }
        }
    }

    #[test]
    fn conversion_agrees_with_tisa() {
        // 25 = `0t10T1`, the example of foundations §1.4.
        assert_eq!(t(25), Trits::new(vec![P, T, O, P]));
        for v in [
            0,
            1,
            -1,
            25,
            -25,
            9841,
            -9841,
            Word::MAX.value(),
            Word::MIN.value(),
        ] {
            let w = Word::new(v.into()).unwrap();
            assert_eq!(t(v), Trits::new(w.to_trits().to_vec()), "{v}");
            assert_eq!(t(v).to_word(), Some(w));
        }
    }

    #[test]
    fn representation_is_canonical() {
        assert_eq!(t(5).sub(&t(5)), Trits::ZERO);
        assert_eq!(Trits::new(vec![P, O, O]), Trits::one());
        assert_eq!(t(0).width(), 0);
    }

    #[test]
    fn high_rounds_to_nearest() {
        // 0t11 (= 4) without its low trit is 0t1 (= 1); 0t1TT (= 5) gives 0t1T (= 2).
        assert_eq!(t(4).high(1).to_i128(), 1);
        assert_eq!(t(5).high(1).to_i128(), 2);
        assert_eq!(t(-5).high(1).to_i128(), -2);
    }

    #[test]
    fn low_wraps() {
        // wrap₉(9 842) = −9 841: the tryte range wraps around.
        assert_eq!(t(9842).low(9).to_i128(), -9841);
        assert_eq!(t(-9842).low(9).to_i128(), 9841);
    }
}
