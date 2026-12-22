//! Real numbers in balanced ternary (`spec/13-ternary-reals.md`), trit by trit.
//!
//! A number is taken apart into its trits and the place of the lowest one. Sums and
//! products are exact, as long as they need to be, and then trits are dropped.
//! Nothing here uses `tisa::real`, which this module checks. Places and counts of
//! trits are host integers, as everywhere in this crate.

// The names of the formulas: numbers are a × 3ᵖ and b × 3ᑫ, with F trits of fraction.
#![allow(clippy::many_single_char_names)]

use tisa::instruction::DivMode;
use tisa::real::{F54, Format};
use tisa::{Trit, Word};

use crate::trits::Trits;

/// A number, or what is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Real {
    /// No number.
    Nan,
    /// ∞ with its sign.
    Infinite(Trit),
    /// An integer × 3 to the power of a place.
    Finite(Trits, i64),
}

use Real::{Finite, Infinite, Nan};
use Trit::{Neg as T, Pos as P, Zero as O};

/// Trits of the exponent field and of the fraction (spec §13.1).
const fn shape(format: Format) -> (usize, usize) {
    match format {
        Format::F27 => (6, 21),
        Format::F54 => (9, 45),
    }
}

/// The exponent field of 1: `1T1T…`, from the top.
fn bias(format: Format) -> i64 {
    let (k, _) = shape(format);
    let field = (0..k).rev().zip([P, T].into_iter().cycle());
    let mut trits = vec![O; k];
    for (i, t) in field {
        trits[i] = t;
    }
    Trits::new(trits).to_i128() as i64
}

/// The largest integer of `n` trits: all of them 1.
fn ones(n: usize) -> Trits {
    Trits::new(vec![P; n])
}

/// The integer of ∞: the exponent field all 1s, and the fraction all Ts.
fn infinity(format: Format) -> Trits {
    let (k, f) = shape(format);
    ones(f).neg().concat(f, &ones(k))
}

impl Real {
    /// The number whose integer is `v`.
    #[must_use]
    pub fn decode(v: &Trits, format: Format) -> Self {
        let (_, f) = shape(format);
        let magnitude = v.abs();
        match magnitude.compare(&infinity(format)) {
            P => return Nan,
            O => return Infinite(v.sign()),
            T => {}
        }
        let (field, fraction) = (magnitude.high(f), magnitude.low(f));
        let least = 1 - bias(format) - f as i64;
        let (m, place) = if field.is_zero() {
            (fraction, least)
        } else {
            let leading = Trits::one().shl(f);
            (leading.add(&fraction), least + field.to_i128() as i64 - 1)
        };
        Finite(m.scale(v.sign()), place)
    }

    /// The integer of the number that is left after a cut to `format` (spec §13.2).
    #[must_use]
    pub fn encode(&self, format: Format) -> Trits {
        let (k, f) = shape(format);
        let (m, place) = match self {
            Nan => return ones(k + f),
            Infinite(s) => return infinity(format).scale(*s),
            Finite(m, place) => (m, *place),
        };
        let least = 1 - bias(format) - f as i64;
        // The lowest place that stays: F below the leading trit, but in the format.
        let lowest = (place + m.width() as i64 - 1 - f as i64).max(least);
        let m = if lowest >= place {
            m.high((lowest - place) as usize)
        } else {
            m.shl((place - lowest) as usize)
        };
        if m.width() <= f {
            return m; // the exponent field is 0
        }
        let field = lowest - least + 1;
        let sign = m.sign();
        let largest = ones(k).to_i128() as i64;
        if field >= largest {
            return infinity(format).scale(sign);
        }
        let field = Trits::from_word(Word::new(field.into()).expect("small"));
        let leading = Trits::one().shl(f);
        m.abs().sub(&leading).concat(f, &field).scale(sign)
    }

    /// The number that a register holds.
    #[must_use]
    pub fn from_register(r: F54) -> Self {
        Self::decode(&trits(r), Format::F54)
    }

    /// The 54 trits of a register after an operation with a result in `format`.
    #[must_use]
    pub fn widened(&self, format: Format) -> Trits {
        Self::decode(&self.encode(format), format).encode(Format::F54)
    }

    /// What a register holds after an operation with a result in `format`.
    #[must_use]
    pub fn to_register(&self, format: Format) -> F54 {
        register(&self.widened(format))
    }

    /// The opposite.
    #[must_use]
    pub fn neg(&self) -> Self {
        match self {
            Nan => Nan,
            Infinite(s) => Infinite(-*s),
            Finite(m, place) => Finite(m.neg(), *place),
        }
    }

    fn sign(&self) -> Trit {
        match self {
            Nan => O,
            Infinite(s) => *s,
            Finite(m, _) => m.sign(),
        }
    }

    /// The exact sum.
    #[must_use]
    pub fn add(&self, other: &Self) -> Self {
        match (self, other) {
            (Nan, _) | (_, Nan) => Nan,
            (Infinite(s), Infinite(t)) if s != t => Nan,
            (Infinite(s), _) | (_, Infinite(s)) => Infinite(*s),
            (Finite(a, p), Finite(b, q)) => {
                let place = *p.min(q);
                let a = a.shl((p - place) as usize);
                Finite(a.add(&b.shl((q - place) as usize)), place)
            }
        }
    }

    /// The exact product.
    #[must_use]
    pub fn mul(&self, other: &Self) -> Self {
        match (self, other) {
            (Nan, _) | (_, Nan) => Nan,
            (Finite(a, p), Finite(b, q)) => Finite(a.mul(b), p + q),
            _ => match times(self.sign(), other.sign()) {
                O => Nan,
                s => Infinite(s),
            },
        }
    }

    /// The quotient, with more trits than `format` has: cutting it again changes
    /// nothing.
    #[must_use]
    pub fn div(&self, other: &Self, format: Format) -> Self {
        let sign = times(self.sign(), other.sign());
        match (self, other) {
            (Nan, _) | (_, Nan) | (Infinite(_), Infinite(_)) => Nan,
            (Infinite(s), Finite(b, _)) => Infinite(if b.sign() == T { -*s } else { *s }),
            (Finite(..), Infinite(_)) => Finite(Trits::ZERO, 0),
            (Finite(a, _), Finite(b, _)) if b.is_zero() => match a.sign() {
                O => Nan,
                s => Infinite(s),
            },
            (Finite(a, p), Finite(b, q)) => {
                let (_, f) = shape(format);
                let extra = b.width() + f + 3;
                let divisor = b.abs();
                let (quotient, rest) = long_division(&a.abs().shl(extra), &divisor);
                // To nearest, as a cut would do it. If just half is left the trits
                // that follow are all 1, and dropping them goes toward 0.
                let up = rest.add(&rest).compare(&divisor) == P;
                let quotient = if up {
                    quotient.add(&Trits::one())
                } else {
                    quotient
                };
                Finite(quotient.scale(sign), p - q - extra as i64)
            }
        }
    }

    /// The square root, with trits enough for `format`.
    #[must_use]
    pub fn sqrt(&self, format: Format) -> Self {
        match self {
            Finite(m, place) if m.sign() != T => {
                let (_, f) = shape(format);
                let odd = place.rem_euclid(2);
                let pairs = f + 3;
                let m = m.shl(odd as usize + 2 * pairs);
                // The largest integer whose square is not above m, trit by trit.
                let mut root = Trits::ZERO;
                for i in (0..=m.width() / 2 + 1).rev() {
                    let step = Trits::one().shl(i);
                    for _ in 0..2 {
                        let next = root.add(&step);
                        if next.mul(&next).compare(&m) != P {
                            root = next;
                        }
                    }
                }
                // To nearest: (root + 1/2)² is root² + root and 1/4.
                let rest = m.sub(&root.mul(&root));
                if rest.compare(&root) == P {
                    root = root.add(&Trits::one());
                }
                Finite(root, (place - odd) / 2 - pairs as i64)
            }
            Infinite(P) => Infinite(P),
            _ => Nan,
        }
    }

    /// The order of two numbers, or `None` with a NaN.
    #[must_use]
    pub fn compare(&self, other: &Self) -> Option<Trit> {
        if *self == Nan || *other == Nan {
            return None;
        }
        // ∞ is as good as a number that is larger than all others.
        let finite = |x: &Self| match x {
            Infinite(s) => Finite(Trits::new(vec![*s]), 5000),
            x => x.clone(),
        };
        Some(finite(self).add(&finite(other).neg()).sign())
    }

    /// The integer that is near it in the way of `mode` (`FTOW`).
    #[must_use]
    pub fn to_integer(&self, mode: DivMode) -> Word {
        let (m, place) = match self {
            Nan => return Word::MAX,
            Infinite(s) => (Trits::new(vec![*s]), 27),
            Finite(m, place) => (m.clone(), *place),
        };
        if m.is_zero() {
            return Word::ZERO;
        }
        if place >= 0 {
            return bounded(&m.shl(place.min(60) as usize));
        }
        // Dropping trits gives the nearest, and what was dropped has the sign of the
        // error.
        let nearest = m.high(-place as usize);
        let dropped = m.low(-place as usize).sign();
        let correct = match mode {
            DivMode::Floor if dropped == T => T,
            DivMode::Truncate if times(dropped, m.sign()) == T => -m.sign(),
            // To nearest it is right.
            _ => O,
        };
        bounded(&nearest.add(&Trits::new(vec![correct])))
    }
}

/// The 54 trits of a register.
#[must_use]
pub fn trits(r: F54) -> Trits {
    let (high, low) = r.to_words();
    Trits::from_word(low).concat(27, &Trits::from_word(high))
}

/// The register with these 54 trits.
#[must_use]
pub fn register(v: &Trits) -> F54 {
    let word = |t: Trits| t.to_word().expect("a word");
    F54::from_words(word(v.high(27)), word(v.low(27)))
}

/// The word nearest to `v`.
fn bounded(v: &Trits) -> Word {
    v.to_word()
        .unwrap_or_else(|| ones(27).scale(v.sign()).to_word().expect("27 trits"))
}

fn times(a: Trit, b: Trit) -> Trit {
    Trits::new(vec![a]).scale(b).sign()
}

/// ⌊`a` / `b`⌋ and what is left, for `a` ≥ 0 and `b` > 0.
fn long_division(a: &Trits, b: &Trits) -> (Trits, Trits) {
    let (mut q, mut r) = (Trits::ZERO, a.clone());
    for i in (0..=a.width()).rev() {
        let shifted = b.shl(i);
        while r.compare(&shifted) != T {
            r = r.sub(&shifted);
            q = q.add(&Trits::one().shl(i));
        }
    }
    (q, r)
}
