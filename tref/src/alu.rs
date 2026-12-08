//! The computations of the base instruction set (spec §5.3–§5.6), written
//! over [`Trits`] and truth tables, independently of [`tisa::semantics`].
//!
//! Each function takes and returns 27-trit values; wrap27 is [`Trits::low`].

use tisa::instruction::{DivMode, RegOp};
use tisa::ternary::Trit;

use crate::trits::Trits;

use Trit::{Neg as T, Pos as P, Zero as O};

/// The number of trits in a word.
pub const WORD: usize = 27;

/// A two-input truth table, indexed `[a][b]` in the order `T`, `0`, `1`.
type Table = [[Trit; 3]; 3];

/// The truth tables of foundations §2.2 and §2.3, copied row by row.
const MIN: Table = [[T, T, T], [T, O, O], [T, O, P]];
const MAX: Table = [[T, O, P], [O, O, P], [P, P, P]];
const MUL: Table = [[P, O, T], [O, O, O], [T, O, P]];
const SUM: Table = [[P, T, O], [T, O, P], [O, P, T]];
const CONS: Table = [[T, O, O], [O, O, O], [O, O, P]];

fn lookup(table: &Table, a: Trit, b: Trit) -> Trit {
    let row = |t: Trit| match t {
        T => 0,
        O => 1,
        P => 2,
    };
    table[row(a)][row(b)]
}

/// The tritwise operation of `TMIN` … `TCONS` (spec §5.5).
fn tritwise(table: &Table, a: &Trits, b: &Trits) -> Trits {
    a.tritwise(b, WORD, |p, q| lookup(table, p, q))
}

/// `x[rd]` of a register–register operation of the base set, or `None` for
/// the operations of extension "B", which this model does not cover.
#[must_use]
pub fn reg_op(op: RegOp, a: &Trits, b: &Trits) -> Option<Trits> {
    Some(match op {
        RegOp::Add => a.add(b).low(WORD),
        RegOp::Sub => a.sub(b).low(WORD),
        RegOp::Mul => a.mul(b).low(WORD),
        // The 54-trit product without its low word.
        RegOp::Mulh => a.mul(b).high(WORD),
        RegOp::Cmp => Trits::new(vec![a.compare(b)]),
        RegOp::Sh => shift(a, b),
        RegOp::Tmin => tritwise(&MIN, a, b),
        RegOp::Tmax => tritwise(&MAX, a, b),
        RegOp::Tmul => tritwise(&MUL, a, b),
        RegOp::Tsum => tritwise(&SUM, a, b),
        RegOp::Tcons => tritwise(&CONS, a, b),
        RegOp::Band | RegOp::Bor | RegOp::Bxor | RegOp::Bsh => return None,
    })
}

/// `shift(v, k)` of spec §5.6: trits move up for positive `k` and are
/// dropped from the bottom for negative `k`.
#[must_use]
pub fn shift(v: &Trits, k: &Trits) -> Trits {
    // The amount is a count of positions, so it becomes a host integer.
    let k = k.to_i128();
    let n = WORD as i128;
    if k >= n || k <= -n {
        Trits::ZERO
    } else if k >= 0 {
        v.shl(k as usize).low(WORD)
    } else {
        v.high((-k) as usize)
    }
}

/// The quotient and remainder of `a / b` in rounding mode `mode` (spec
/// §5.3), or `None` when `b` is 0.
///
/// Long division on the magnitudes first: at each position, from the top,
/// subtract the shifted divisor as long as it fits (at most twice, since
/// the base is 3). That gives the truncating quotient; the other modes move
/// it by one step when the remainder has the wrong sign or is too large.
#[must_use]
pub fn divide(mode: DivMode, a: &Trits, b: &Trits) -> Option<(Trits, Trits)> {
    if b.is_zero() {
        return None;
    }
    let (sa, sb) = (a.sign(), b.sign());
    let divisor = b.abs();
    let (mut q, mut r) = (Trits::ZERO, a.abs());
    for i in (0..WORD).rev() {
        let shifted = divisor.shl(i);
        while r >= shifted {
            r = r.sub(&shifted);
            q = q.add(&Trits::one().shl(i));
        }
    }
    // Truncation: |q| = ⌊|a| / |b|⌋, the sign of q is sa × sb, and r takes
    // the sign of a.
    let sq = lookup(&MUL, sa, sb);
    let (mut q, mut r) = (q.scale(sq), r.scale(sa));
    match mode {
        DivMode::Truncate => {}
        DivMode::Floor => {
            // A non-zero remainder must have the sign of b.
            if !r.is_zero() && r.sign() != sb {
                q = q.sub(&Trits::one());
                r = r.add(b);
            }
        }
        DivMode::Nearest => {
            // Round away from zero only when |r| > |b| / 2: ties stay truncated.
            if r.abs().add(&r.abs()) > divisor {
                q = q.add(&Trits::new(vec![sq]));
                r = r.sub(&b.scale(sq));
            }
        }
    }
    Some((q, r))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tisa::Word;

    fn t(v: i64) -> Trits {
        Trits::from_word(Word::new(v.into()).unwrap())
    }

    fn v(x: &Trits) -> i128 {
        x.to_i128()
    }

    #[test]
    fn tables_match_their_definitions() {
        let all = [T, O, P];
        for a in all {
            for b in all {
                assert_eq!(lookup(&MIN, a, b), a.min(b));
                assert_eq!(lookup(&MAX, a, b), a.max(b));
                assert_eq!(lookup(&MUL, a, b) as i8, a as i8 * b as i8);
                assert_eq!((lookup(&SUM, a, b) as i8 - (a as i8 + b as i8)) % 3, 0);
                assert_eq!(lookup(&CONS, a, b), if a == b { a } else { O });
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
        for (a, b, tr, ne, fl) in table {
            for (mode, (q, r)) in [
                (DivMode::Truncate, tr),
                (DivMode::Nearest, ne),
                (DivMode::Floor, fl),
            ] {
                let (rq, rr) = divide(mode, &t(a), &t(b)).unwrap();
                assert_eq!((v(&rq), v(&rr)), (q, r), "{a} / {b} {mode:?}");
            }
        }
        assert_eq!(divide(DivMode::Nearest, &t(1), &Trits::ZERO), None);
    }

    #[test]
    fn mul_and_mulh_example_of_spec() {
        // 3²⁶ × 9 = 3 × 3²⁷: MUL yields 0 and MULH yields 3 (spec §5.3).
        let a = Trits::one().shl(26);
        assert_eq!(reg_op(RegOp::Mul, &a, &t(9)), Some(Trits::ZERO));
        assert_eq!(reg_op(RegOp::Mulh, &a, &t(9)), Some(t(3)));
    }

    #[test]
    fn shift_examples() {
        assert_eq!(v(&shift(&t(5), &t(2))), 45);
        assert_eq!(v(&shift(&t(4), &t(-1))), 1);
        assert_eq!(v(&shift(&t(-2), &t(-1))), -1);
        assert_eq!(shift(&t(1), &t(27)), Trits::ZERO);
        assert_eq!(shift(&t(1), &t(-27)), Trits::ZERO);
    }

    #[test]
    fn binary_operations_are_not_modelled() {
        assert_eq!(reg_op(RegOp::Band, &t(1), &t(1)), None);
    }
}
