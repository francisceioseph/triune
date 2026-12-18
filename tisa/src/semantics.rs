//! The value semantics of every computational instruction, as pure functions.
//!
//! Nothing here touches registers, memory or `pc`: an emulator supplies the
//! operands and stores the results. Keeping the arithmetic pure lets it be
//! tested directly against the tables of the specification, and lets several
//! machines (TVM, a reference model, a future JIT) share one definition.

use crate::instruction::{DivMode, RegOp, Width};
use crate::ternary::{Planes, Word, pow3, split};

/// `x[rd]` of a register–register operation with a zero `fn` field
/// (spec §5.3–§5.6 and §6.5–§6.6). Immediate forms use the same function,
/// with the immediate as `b`.
#[must_use]
#[inline]
pub fn alu(op: RegOp, a: Word, b: Word) -> Word {
    match op {
        RegOp::Add => a.wrapping_add(b.value()),
        RegOp::Sub => a.wrapping_add(-b.value()),
        RegOp::Mul => a.wrapping_mul(b),
        RegOp::Mulh => mul_high(a, b),
        RegOp::Cmp => compare(a, b),
        RegOp::Sh => shift(a, b.value()),
        RegOp::Tmin | RegOp::Tmax | RegOp::Tmul | RegOp::Tsum | RegOp::Tcons => {
            tritwise(op, a.into(), b.into()).into()
        }
        RegOp::Band => Word::wrapping(i128::from(a.value() & b.value())),
        RegOp::Bor => Word::wrapping(i128::from(a.value() | b.value())),
        RegOp::Bxor => Word::wrapping(i128::from(a.value() ^ b.value())),
        RegOp::Bsh => binary_shift(a, b.value()),
    }
}

/// `sign(a − b)` as a word: −1, 0 or +1. Exact, never wraps (spec §5.4).
#[must_use]
#[inline]
pub fn compare(a: Word, b: Word) -> Word {
    a.compare(b)
}

/// The high word of the exact 54-trit product: `MULH` (spec §5.3).
#[must_use]
pub fn mul_high(a: Word, b: Word) -> Word {
    let (high, _) = split(i128::from(a) * i128::from(b), Word::TRITS);
    // |a × b| < 3⁵⁴ / 4, so the high word is within the word range.
    Word::new(high).expect("the high word of a product fits a word")
}

/// The tritwise operations of spec §5.5 on all 27 trits at once: each says
/// when a trit of the result is 1, and when it is T.
fn tritwise(op: RegOp, a: Planes, b: Planes) -> Planes {
    let (pos, neg) = match op {
        RegOp::Tmin => (a.pos & b.pos, a.neg | b.neg),
        RegOp::Tmax => (a.pos | b.pos, a.neg & b.neg),
        RegOp::Tmul => (a.pos & b.pos | a.neg & b.neg, a.pos & b.neg | a.neg & b.pos),
        // Addition modulo 3: a trit with a 0 stays, 1 + 1 is T, T + T is 1.
        RegOp::Tsum => {
            let (a_set, b_set) = (a.pos | a.neg, b.pos | b.neg);
            (
                a.pos & !b_set | b.pos & !a_set | a.neg & b.neg,
                a.neg & !b_set | b.neg & !a_set | a.pos & b.pos,
            )
        }
        RegOp::Tcons => (a.pos & b.pos, a.neg & b.neg),
        _ => unreachable!("the caller sends only tritwise operations"),
    };
    Planes { pos, neg }
}

/// Quotient and remainder of `a / b` in rounding mode `mode` (spec §5.3),
/// or `None` if `b` is 0 (*integer-divide-by-zero*).
///
/// The result always satisfies `a = q × b + r` and never overflows: the
/// balanced range is symmetric.
#[must_use]
#[inline]
pub fn divide(mode: DivMode, a: Word, b: Word) -> Option<(Word, Word)> {
    let (a, b) = (a.value(), b.value());
    if b == 0 {
        return None;
    }
    // Truncating division, as Rust's `/` and `%` do.
    let (mut q, mut r) = (a / b, a % b);
    match mode {
        DivMode::Truncate => {}
        DivMode::Floor => {
            if r != 0 && (r < 0) != (b < 0) {
                q -= 1;
                r += b;
            }
        }
        DivMode::Nearest => {
            // Move one step away from zero only when |r| is more than half of
            // |b|; at exactly half (a tie) the truncated quotient stays.
            if 2 * r.unsigned_abs() > b.unsigned_abs() {
                let step = a.signum() * b.signum();
                q += step;
                r -= step * b;
            }
        }
    }
    let word = |v: i64| Word::new(v.into()).expect("quotient and remainder fit a word");
    Some((word(q), word(r)))
}

/// The ternary shift of `SH` (spec §5.6): left for positive `k`, right
/// (rounding to nearest) for negative `k`.
#[must_use]
#[inline]
pub fn shift(v: Word, k: i64) -> Word {
    let n = i64::from(Word::TRITS);
    if k >= n || k <= -n {
        Word::ZERO
    } else if k >= 0 {
        // |v| × 3²⁶ < 2¹²⁸, so the product is exact before wrapping.
        Word::wrapping(i128::from(v) * pow3(k as u32))
    } else {
        // Dropping the low −k trits.
        let (high, _) = split(v.into(), k.unsigned_abs() as u32);
        Word::new(high).expect("a right shift makes a value smaller")
    }
}

/// `bshift` of `BSH` (spec §6.6): left is exact multiplication by 2ᵏ then
/// wrap27; right is ⌊v / 2⁻ᵏ⌋.
#[must_use]
#[inline]
pub fn binary_shift(v: Word, k: i64) -> Word {
    if k >= 64 {
        Word::ZERO
    } else if k >= 0 {
        // |v| < 2⁴², so |v| × 2⁶³ < 2¹⁰⁵: exact in i128.
        Word::wrapping(i128::from(v) << k)
    } else {
        // An arithmetic right shift floors. Beyond 62 bits only the sign is left.
        let n = k.unsigned_abs().min(63);
        Word::new(i128::from(v.value() >> n)).expect("a right shift makes a value smaller")
    }
}

/// wrapU(v, n) or wrapS(v, n) of spec §6.3, according to the width's signedness.
#[must_use]
#[inline]
pub fn wrap_binary(v: i128, width: Width) -> i128 {
    let modulus = 1_i128 << width.bits();
    // The remainder by a power of two is the low bits, also of a negative
    // value in two's complement.
    let u = v & (modulus - 1);
    if width.is_signed() && u >= modulus / 2 {
        u - modulus
    } else {
        u
    }
}

/// `WRAPU` / `WRAPS` (spec §6.7).
#[must_use]
#[inline]
pub fn wrap_to(v: Word, width: Width) -> Word {
    // `wrap_binary` in 64 bits: move the low bits to the top and back.
    let up = 64 - u32::from(width.bits());
    let top = v.value() << up;
    let value = if width.is_signed() {
        top >> up
    } else {
        (top as u64 >> up) as i64
    };
    Word::new(value.into()).expect("a 32-bit value fits a word")
}

/// `BMULU` / `BMULS` (spec §6.8): the exact product, wrapped to a binary width.
#[must_use]
#[inline]
pub fn binary_mul(a: Word, b: Word, width: Width) -> Word {
    Word::new(wrap_binary(i128::from(a) * i128::from(b), width))
        .expect("a 32-bit value fits a word")
}

/// `BMULH` (spec §6.8): wrap27(⌊a × b / 2ⁿ⌋).
#[must_use]
#[inline]
pub fn binary_mul_high(a: Word, b: Word, width: Width) -> Word {
    Word::wrapping((i128::from(a) * i128::from(b)) >> width.bits())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ternary::Trit;

    fn w(v: i64) -> Word {
        Word::new(v.into()).unwrap()
    }

    #[test]
    fn mul_and_mulh_example() {
        // 3²⁶ × 9 = 3 × 3²⁷: MUL yields 0 and MULH yields 3 (spec §5.3).
        let a = w(pow3(26) as i64);
        assert_eq!(alu(RegOp::Mul, a, w(9)), w(0));
        assert_eq!(alu(RegOp::Mulh, a, w(9)), w(3));
    }

    #[test]
    fn mul_high_and_low_recombine() {
        for (a, b) in [
            (Word::MAX, Word::MAX),
            (Word::MIN, Word::MAX),
            (w(123_456_789), w(-987_654_321)),
        ] {
            let low = alu(RegOp::Mul, a, b);
            let high = alu(RegOp::Mulh, a, b);
            assert_eq!(
                i128::from(high) * pow3(27) + i128::from(low),
                i128::from(a) * i128::from(b)
            );
        }
    }

    /// The operations on masks agree with the tables of spec §5.5 applied
    /// one trit at a time, for every pair of trits at every position.
    #[test]
    fn tritwise_operations_agree_with_one_trit_at_a_time() {
        let sign = |v: i8| Trit::sign(v.into());
        let sum = |p: Trit, q: Trit| match p.value() + q.value() {
            2 => Trit::Neg,
            -2 => Trit::Pos,
            v => sign(v),
        };
        let check = |a: Word, b: Word| {
            for (op, expected) in [
                (RegOp::Tmin, a.tritwise(b, core::cmp::min)),
                (RegOp::Tmax, a.tritwise(b, core::cmp::max)),
                (
                    RegOp::Tmul,
                    a.tritwise(b, |p, q| sign(p.value() * q.value())),
                ),
                (RegOp::Tsum, a.tritwise(b, sum)),
                (
                    RegOp::Tcons,
                    a.tritwise(b, |p, q| if p == q { p } else { Trit::Zero }),
                ),
            ] {
                assert_eq!(alu(op, a, b), expected, "{op:?} {a} {b}");
            }
        };
        // Steps that share no factor with 3 visit every pair of trits at
        // every position many times.
        let (mut a, mut b) = (Word::MIN, Word::MAX);
        for _ in 0..20_000 {
            check(a, b);
            a = a.wrapping_add(1_234_567_891);
            b = b.wrapping_add(-98_765_432_101);
        }
    }

    #[test]
    fn wrapping_a_word_agrees_with_the_definition() {
        for code in (-32..=32).filter(|&c| c != 0) {
            let width = Width::from_code(code).unwrap();
            let mut v = Word::MIN;
            for _ in 0..500 {
                let expected = wrap_binary(v.into(), width);
                assert_eq!(i128::from(wrap_to(v, width)), expected, "{v} {width:?}");
                v = v.wrapping_add(15_251_194_969);
            }
            for v in [-1, 0, 1, (1 << 31) - 1, 1 << 31, 1 << 32, -(1 << 31)] {
                assert_eq!(
                    i128::from(wrap_to(w(v), width)),
                    wrap_binary(v.into(), width)
                );
            }
        }
    }

    #[test]
    fn division_table_of_spec() {
        // (a, b, truncate, nearest, floor) from spec §5.3.
        let table = [
            (7, 2, (3, 1), (3, 1), (3, 1)),
            (-7, 2, (-3, -1), (-3, -1), (-4, 1)),
            (8, 3, (2, 2), (3, -1), (2, 2)),
            (-8, 3, (-2, -2), (-3, 1), (-3, 1)),
            (8, -3, (-2, 2), (-3, -1), (-3, -1)),
            (-8, -3, (2, -2), (3, 1), (2, -2)),
        ];
        for (a, b, t, n, f) in table {
            for (mode, (q, r)) in [
                (DivMode::Truncate, t),
                (DivMode::Nearest, n),
                (DivMode::Floor, f),
            ] {
                assert_eq!(
                    divide(mode, w(a), w(b)),
                    Some((w(q), w(r))),
                    "{a} / {b} {mode:?}"
                );
            }
        }
        assert_eq!(divide(DivMode::Floor, w(1), w(0)), None);
    }

    #[test]
    fn right_shift_equals_nearest_division() {
        for v in [-1000_i64, -14, -13, -5, -4, 0, 4, 5, 13, 14, 1000] {
            for n in 1..5 {
                let (q, _) = divide(DivMode::Nearest, w(v), w(3_i64.pow(n))).unwrap();
                assert_eq!(shift(w(v), -i64::from(n)), q, "{v} >> {n}");
            }
        }
        assert_eq!(shift(w(1), 27), w(0));
        assert_eq!(shift(w(5), 2), w(45));
    }

    #[test]
    fn tritwise_immediates_pad_with_zero() {
        // TSUM with 0 leaves trits unchanged; TMUL with 0 clears them.
        let v = Word::MAX;
        assert_eq!(alu(RegOp::Tsum, v, w(0)), v);
        assert_eq!(alu(RegOp::Tmul, v, w(0)), w(0));
        // TMUL by all-T trits is tritwise NOT, which is negation.
        let all_neg = Word::from_trits(&[Trit::Neg; 27]);
        assert_eq!(alu(RegOp::Tmul, v, all_neg), Word::MIN);
    }

    #[test]
    fn binary_logic_table_of_spec() {
        assert_eq!(alu(RegOp::Band, w(12), w(10)), w(8));
        assert_eq!(alu(RegOp::Bor, w(12), w(10)), w(14));
        assert_eq!(alu(RegOp::Bxor, w(12), w(10)), w(6));
        assert_eq!(alu(RegOp::Band, w(-8), w(255)), w(248));
        assert_eq!(alu(RegOp::Bxor, w(5), w(-1)), w(-6));
    }

    #[test]
    fn binary_shift_semantics() {
        assert_eq!(binary_shift(w(-7), -1), w(-4));
        assert_eq!(binary_shift(w(1), 32), w(1 << 32));
        assert_eq!(binary_shift(w(1), 64), w(0));
        assert_eq!(binary_shift(w(-1), -1_000_000), w(-1));
        assert_eq!(binary_shift(w(1), 63), Word::wrapping(1_i128 << 63));
    }

    #[test]
    fn wrap_table_of_spec() {
        let u = |n| Width::unsigned(n).unwrap();
        assert_eq!(wrap_to(w(300), u(8)), w(44));
        assert_eq!(wrap_to(w(-1), u(8)), w(255));
        assert_eq!(wrap_to(w(200), Width::signed(8).unwrap()), w(-56));
        assert_eq!(wrap_to(w(-1), u(32)), w(4_294_967_295));
    }

    #[test]
    fn binary_multiplication_table_of_spec() {
        let m = w(4_294_967_295);
        let u32w = Width::unsigned(32).unwrap();
        assert_eq!(alu(RegOp::Mul, m, m), w(-3_284_523_095_247));
        assert_eq!(wrap_to(alu(RegOp::Mul, m, m), u32w), w(1_126_886_193));
        assert_eq!(binary_mul(m, m, u32w), w(1));
        assert_eq!(binary_mul_high(m, m, u32w), w(4_294_967_294));
    }
}
