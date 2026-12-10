//! Balanced-ternary values: trits, trytes and words (`spec/01-data-types.md`).
//!
//! Following ADR-0004, a value is stored as its **integer value** in a host
//! integer, not as an array of trits. The trit structure is recovered with
//! [`split`] when an operation needs it (tritwise logic, shifts, decoding).

use core::fmt;
use core::ops::Neg;

/// Returns 3ⁿ.
///
/// # Panics
///
/// Panics if 3ⁿ does not fit an `i128` (n > 80). Every width in TISA is far
/// below that limit.
#[must_use]
pub const fn pow3(n: u32) -> i128 {
    3_i128.pow(n)
}

/// The largest value of an *n*-trit balanced number: (3ⁿ − 1) / 2.
#[must_use]
pub const fn max_value(n: u32) -> i128 {
    (pow3(n) - 1) / 2
}

/// Reduces `v` into the balanced range of `n` trits: wrapₙ of spec §1.3.
///
/// The result is the unique `w` with |w| ≤ (3ⁿ − 1)/2 and w ≡ v (mod 3ⁿ).
/// It is also the value of the low `n` trits of `v`.
#[must_use]
pub const fn wrap(v: i128, n: u32) -> i128 {
    // Fast path: every value and width of TISA fits 64-bit arithmetic, which
    // is many times faster than 128-bit division on common hosts.
    if n < POW3_64.len() as u32 && v >= i64::MIN as i128 / 2 && v <= i64::MAX as i128 / 2 {
        let modulus = POW3_64[n as usize];
        let r = (v as i64).rem_euclid(modulus);
        return if r > modulus / 2 { r - modulus } else { r } as i128;
    }
    let modulus = pow3(n);
    let r = v.rem_euclid(modulus);
    // The modulus is odd, so `modulus / 2` is exactly (3ⁿ − 1) / 2.
    if r > modulus / 2 { r - modulus } else { r }
}

/// Splits `v` into `(high, low)` with `v = high × 3ⁿ + low`, where `low` is the
/// balanced value of the low `n` trits.
///
/// This is how fields are cut out of an instruction word and how a right
/// shift discards trits: no rounding correction is ever needed, because the
/// low trits of a balanced number are themselves a balanced number.
#[must_use]
pub const fn split(v: i128, n: u32) -> (i128, i128) {
    let low = wrap(v, n);
    if n < POW3_64.len() as u32 && v >= i64::MIN as i128 / 2 && v <= i64::MAX as i128 / 2 {
        return (((v - low) as i64 / POW3_64[n as usize]) as i128, low);
    }
    ((v - low) / pow3(n), low)
}

/// 3ⁿ for n = 0 … 39, the powers that fit an `i64`.
const POW3_64: [i64; 40] = {
    let mut table = [1_i64; 40];
    let mut i = 1;
    while i < 40 {
        table[i] = table[i - 1] * 3;
        i += 1;
    }
    table
};

/// One balanced-ternary digit: −1, 0 or +1 (spec §1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i8)]
pub enum Trit {
    /// −1, written `T`.
    Neg = -1,
    /// 0, written `0`.
    Zero = 0,
    /// +1, written `1`.
    Pos = 1,
}

impl Trit {
    /// The trit's integer value.
    #[must_use]
    pub const fn value(self) -> i8 {
        self as i8
    }

    /// The trit with integer value `v`, if `v` is −1, 0 or +1.
    #[must_use]
    pub const fn from_value(v: i8) -> Option<Self> {
        match v {
            -1 => Some(Self::Neg),
            0 => Some(Self::Zero),
            1 => Some(Self::Pos),
            _ => None,
        }
    }

    /// The sign of `v` as a trit.
    #[must_use]
    pub const fn sign(v: i128) -> Self {
        if v < 0 {
            Self::Neg
        } else if v > 0 {
            Self::Pos
        } else {
            Self::Zero
        }
    }

    /// The symbol used in `0t` literals: `T`, `0` or `1`.
    #[must_use]
    pub const fn symbol(self) -> char {
        match self {
            Self::Neg => 'T',
            Self::Zero => '0',
            Self::Pos => '1',
        }
    }

    /// The trit written as `c` in a `0t` literal.
    #[must_use]
    pub const fn from_symbol(c: char) -> Option<Self> {
        match c {
            'T' => Some(Self::Neg),
            '0' => Some(Self::Zero),
            '1' => Some(Self::Pos),
            _ => None,
        }
    }
}

impl Neg for Trit {
    type Output = Self;

    fn neg(self) -> Self {
        match self {
            Self::Neg => Self::Pos,
            Self::Zero => Self::Zero,
            Self::Pos => Self::Neg,
        }
    }
}

impl fmt::Display for Trit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.symbol())
    }
}

/// A 9-trit value, the smallest addressable unit of memory (spec §1.2).
///
/// The invariant |value| ≤ 9 841 holds for every `Tryte`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tryte(i16);

impl Tryte {
    /// Number of trits in a tryte.
    pub const TRITS: u32 = 9;
    /// The largest tryte, +9 841.
    pub const MAX: Self = Self(max_value(Self::TRITS) as i16);
    /// The smallest tryte, −9 841.
    pub const MIN: Self = Self(-Self::MAX.0);
    /// The tryte 0.
    pub const ZERO: Self = Self(0);

    /// The tryte with value `v`, if it is in range.
    #[must_use]
    pub const fn new(v: i128) -> Option<Self> {
        if v >= Self::MIN.0 as i128 && v <= Self::MAX.0 as i128 {
            // In range, so it fits i16.
            Some(Self(v as i16))
        } else {
            None
        }
    }

    /// `v` wrapped into a tryte: the low 9 trits of `v` (wrap₉).
    #[must_use]
    pub const fn wrapping(v: i128) -> Self {
        Self(wrap(v, Self::TRITS) as i16)
    }

    /// The tryte's integer value.
    #[must_use]
    pub const fn value(self) -> i16 {
        self.0
    }
}

impl From<Tryte> for i64 {
    fn from(t: Tryte) -> Self {
        t.0.into()
    }
}

impl From<Tryte> for i128 {
    fn from(t: Tryte) -> Self {
        t.0.into()
    }
}

impl fmt::Display for Tryte {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// A 27-trit value: the width of registers, addresses and instructions (spec §1.2).
///
/// The invariant |value| ≤ 3 812 798 742 493 holds for every `Word`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Word(i64);

impl Word {
    /// Number of trits in a word.
    pub const TRITS: u32 = 27;
    /// Number of trytes in a word.
    pub const TRYTES: usize = 3;
    /// The largest word, +3 812 798 742 493.
    pub const MAX: Self = Self(max_value(Self::TRITS) as i64);
    /// The smallest word, −3 812 798 742 493.
    pub const MIN: Self = Self(-Self::MAX.0);
    /// The word 0.
    pub const ZERO: Self = Self(0);

    /// The word with value `v`, if it is in range.
    #[must_use]
    pub const fn new(v: i128) -> Option<Self> {
        if v >= Self::MIN.0 as i128 && v <= Self::MAX.0 as i128 {
            // In range, so it fits i64.
            Some(Self(v as i64))
        } else {
            None
        }
    }

    /// `v` wrapped into a word: wrap27 of spec §1.3.
    #[must_use]
    pub const fn wrapping(v: i128) -> Self {
        Self(wrap(v, Self::TRITS) as i64)
    }

    /// The word's integer value.
    #[must_use]
    pub const fn value(self) -> i64 {
        self.0
    }

    /// `self + rhs`, wrapped: the address and `pc` arithmetic of spec §3.1.
    #[must_use]
    pub const fn wrapping_add(self, rhs: i64) -> Self {
        // Most sums stay in range, and need no reduction.
        if let Some(v) = self.0.checked_add(rhs) {
            if v >= Self::MIN.0 && v <= Self::MAX.0 {
                return Self(v);
            }
        }
        Self::wrapping(self.0 as i128 + rhs as i128)
    }

    /// Whether the word is a multiple of 3, using the Euclidean modulus (spec §3.3).
    #[must_use]
    pub const fn is_aligned(self) -> bool {
        self.0.rem_euclid(3) == 0
    }

    /// Trit `t_i` of the word.
    ///
    /// # Panics
    ///
    /// Panics if `i` ≥ 27.
    #[must_use]
    pub const fn trit(self, i: u32) -> Trit {
        assert!(i < Self::TRITS, "trit index out of range");
        // In 64 bits: drop the low i trits, then take the balanced digit.
        let p = POW3_64[i as usize];
        let low = (self.0 + p / 2).rem_euclid(p) - p / 2;
        let high = (self.0 - low) / p;
        Trit::sign(((high + 1).rem_euclid(3) - 1) as i128)
    }

    /// The word's trits, least significant (`t0`) first.
    #[must_use]
    pub fn to_trits(self) -> [Trit; 27] {
        let mut trits = [Trit::Zero; 27];
        let mut rest = self.0;
        for t in &mut trits {
            // The balanced digit: rest mod 3 in −1 … 1.
            let low = (rest + 1).rem_euclid(3) - 1;
            *t = Trit::sign(low.into());
            rest = (rest - low) / 3;
        }
        trits
    }

    /// The word whose trits, least significant first, are `trits`.
    #[must_use]
    pub fn from_trits(trits: &[Trit; 27]) -> Self {
        let v = trits
            .iter()
            .rev()
            .fold(0_i64, |acc, t| acc * 3 + i64::from(t.value()));
        Self(v)
    }

    /// Applies `f` to each pair of corresponding trits: `tritwise` of spec §5.1.
    #[must_use]
    pub fn tritwise(self, rhs: Self, f: impl Fn(Trit, Trit) -> Trit) -> Self {
        let (a, b) = (self.to_trits(), rhs.to_trits());
        let mut out = [Trit::Zero; 27];
        for i in 0..27 {
            out[i] = f(a[i], b[i]);
        }
        Self::from_trits(&out)
    }

    /// The word's three trytes, least significant first (spec §3.2).
    #[must_use]
    pub const fn to_trytes(self) -> [Tryte; 3] {
        let (rest, t0) = split(self.0 as i128, Tryte::TRITS);
        let (t2, t1) = split(rest, Tryte::TRITS);
        [Tryte(t0 as i16), Tryte(t1 as i16), Tryte(t2 as i16)]
    }

    /// The word stored in three trytes, least significant first (spec §3.2).
    #[must_use]
    pub const fn from_trytes(trytes: [Tryte; 3]) -> Self {
        let base = pow3(Tryte::TRITS);
        let v = trytes[0].0 as i128 + base * (trytes[1].0 as i128 + base * trytes[2].0 as i128);
        Self(v as i64)
    }
}

impl From<Tryte> for Word {
    fn from(t: Tryte) -> Self {
        Self(t.0.into())
    }
}

impl From<Word> for i64 {
    fn from(w: Word) -> Self {
        w.0
    }
}

impl From<Word> for i128 {
    fn from(w: Word) -> Self {
        w.0.into()
    }
}

impl fmt::Display for Word {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_match_spec() {
        assert_eq!(Tryte::MAX.value(), 9841);
        assert_eq!(Word::MAX.value(), 3_812_798_742_493);
        assert_eq!(Word::MIN.value(), -3_812_798_742_493);
    }

    #[test]
    fn wrap_is_balanced_modulus() {
        assert_eq!(wrap(14, 3), -13);
        assert_eq!(wrap(-14, 3), 13);
        assert_eq!(wrap(13, 3), 13);
        assert_eq!(Word::wrapping(i128::from(Word::MAX.value()) + 1), Word::MIN);
    }

    #[test]
    fn split_recombines() {
        for v in -1000..=1000 {
            for n in 0..8 {
                let (h, l) = split(v, n);
                assert_eq!(h * pow3(n) + l, v);
                assert!(l.abs() <= max_value(n));
            }
        }
    }

    #[test]
    fn trits_round_trip() {
        // 6 = 0t1T0: t0 = 0, t1 = T, t2 = 1.
        let w = Word::new(6).unwrap();
        assert_eq!(w.trit(0), Trit::Zero);
        assert_eq!(w.trit(1), Trit::Neg);
        assert_eq!(w.trit(2), Trit::Pos);
        for v in [
            0,
            1,
            -1,
            6,
            19683,
            -123_456_789,
            Word::MAX.value(),
            Word::MIN.value(),
        ] {
            let w = Word::new(v.into()).unwrap();
            assert_eq!(Word::from_trits(&w.to_trits()), w);
            assert_eq!(Word::from_trytes(w.to_trytes()), w);
        }
    }

    #[test]
    fn negation_inverts_every_trit() {
        let w = Word::new(123_456).unwrap();
        let neg = Word::new(-123_456).unwrap();
        assert_eq!(w.to_trits().map(|t| -t), neg.to_trits());
    }

    #[test]
    fn alignment_uses_euclidean_modulus() {
        assert!(Word::new(-3).unwrap().is_aligned());
        assert!(!Word::new(-1).unwrap().is_aligned());
        assert!(Word::new(19683).unwrap().is_aligned());
    }
}
