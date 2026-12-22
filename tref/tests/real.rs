//! Real numbers three times (spec chapter 13): `tisa` on host integers, `tref` on
//! trits, and the exact fractions of `scripts/ternary_float.py`, whose results are in
//! `real.txt`. Then `tisa` against `tref` on random numbers.

use tisa::instruction::DivMode;
use tisa::real::{self, F54, Format};
use tisa::ternary::max_value;
use tisa::{Trit, Word};
use tref::real::Real;

/// How many random operations to compare, unless `TREF_TRIALS` says otherwise.
const TRIALS: u64 = 20_000;

#[allow(clippy::many_single_char_names)]
/// The result of an operation in `tisa` and in `tref`, each as an integer.
fn both(op: &str, format: Format, [a, b, c]: [F54; 3], b_raw: i128) -> (i128, i128) {
    let [x, y, z] = [a, b, c].map(Real::from_register);
    let done = |t: F54, r: &Real| (t.integer(), r.to_register(format).integer());
    match op {
        "add" => done(real::add(a, b, format), &x.add(&y)),
        "sub" => done(real::sub(a, b, format), &x.add(&y.neg())),
        "mul" => done(real::mul(a, b, format), &x.mul(&y)),
        "fma" => done(real::fma(a, b, c, format), &x.mul(&y).add(&z)),
        "div" => done(real::div(a, b, format), &x.div(&y, format)),
        "sqrt" => done(real::sqrt(a, format), &x.sqrt(format)),
        "cmp" => (
            real::compare(a, b).into(),
            x.compare(&y).map_or(2, |t: Trit| t.value().into()),
        ),
        "int" => {
            let mode = [DivMode::Floor, DivMode::Truncate, DivMode::Nearest][(b_raw + 1) as usize];
            (real::to_word(a, mode).into(), x.to_integer(mode).into())
        }
        _ => panic!("{op}"),
    }
}

#[test]
fn exact_fractions_agree() {
    let mut count = 0;
    for line in include_str!("real.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        let mut parts = line.split(' ');
        let (op, format) = (parts.next().unwrap(), parts.next().unwrap());
        let format = if format == "W" {
            Format::F27
        } else {
            Format::F54
        };
        let [a, b, c, expected] = [(); 4].map(|()| parts.next().unwrap().parse::<i128>().unwrap());
        if op == "from" {
            let w = Word::new(a).unwrap();
            let model = Real::Finite(tref::trits::Trits::from_word(w), 0);
            assert_eq!(real::from_word(w, format).integer(), expected, "{line}");
            assert_eq!(model.to_register(format).integer(), expected, "{line}");
        } else {
            let numbers = [a, b, c].map(|v| F54::from_integer(v).unwrap());
            assert_eq!(both(op, format, numbers, b), (expected, expected), "{line}");
        }
        count += 1;
    }
    assert_eq!(count, 6000);
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn balanced(&mut self, max: i128) -> i128 {
        let wide = i128::from(self.next()) << 32 ^ i128::from(self.next());
        wide % (max + 1) * if self.next() % 2 == 0 { 1 } else { -1 }
    }

    /// Mostly of a size with the others, so that they meet.
    fn number(&mut self) -> F54 {
        let v = match self.next() % 6 {
            0 => self.balanced(max_value(54)),
            1 => self.balanced(max_value(49)),
            2 => return real::from_word(Word::from(self.balanced(9999) as i32), Format::F54),
            3 => {
                let near = 4921 * 3_i128.pow(45) + self.balanced(max_value(48));
                return F54::from_integer(near).unwrap().cut(Format::F27);
            }
            _ => 4921 * 3_i128.pow(45) + self.balanced(max_value(50)),
        };
        let r = F54::from_integer(v).unwrap();
        if self.next() % 2 == 0 { r } else { -r }
    }
}

#[test]
fn the_model_agrees_on_random_numbers() {
    let trials = std::env::var("TREF_TRIALS").map_or(TRIALS, |v| v.parse().unwrap());
    let mut rng = Rng(1);
    let ops = ["add", "sub", "mul", "fma", "div", "sqrt", "cmp", "int"];
    for trial in 0..trials {
        let op = ops[(trial % 8) as usize];
        let format = [Format::F27, Format::F54][(rng.next() % 2) as usize];
        let mut n = [rng.number(), rng.number(), rng.number()];
        if op == "fma" && trial % 3 == 0 {
            n[2] = -real::mul(n[0], n[1], Format::F54);
        }
        let mode = i128::from(rng.next() % 3) - 1;
        let (t, r) = both(op, format, n, mode);
        assert_eq!(t, r, "trial {trial}: {op} {format:?} {n:?} {mode}");
    }
}
