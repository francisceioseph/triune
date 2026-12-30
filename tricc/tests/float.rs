//! `float` and `double` in software (ADR-0095), compared with the host's
//! hardware: the same program in Tri-C and in Rust, on the same operands.

use tricc::{Input, Options, build};
use tvm::env::MinimalEnv;
use tvm::machine::{Config, Machine, Stop};

/// How many pairs of operands.
const PAIRS: u64 = 3000;

/// Writes 24 results for each pair, as 8 octets each. `SPECIAL` holds the
/// values at the ends of the formats and near them.
const PROGRAM: &str = r"
#include <triune.h>
union d { double d; unsigned long u; };
union f { float f; unsigned u; };
static unsigned long state = 88172645463325252ul;
static unsigned long next(void) {
    state ^= state << 13; state ^= state >> 7; state ^= state << 17;
    return state * 2685821657736338717ul;
}
static const unsigned long special[] = { SPECIAL };
#define SPECIALS (sizeof special / sizeof *special)
static unsigned long operand(unsigned long near) {
    unsigned long v = next(), k = next() >> 40;
    switch (k % 7) {
    case 0: return special[(k >> 3) % SPECIALS] | (k >> 16 & 1) << 63;
    case 1: return (v & 0x800ffffffffffffful) | ((near >> 52) + (k >> 4) % 120 - 60 & 0x7ff) << 52;
    case 2: return near ^ 1ul << (k >> 4) % 64;
    case 3: return near ^ v >> (k >> 4) % 60;
    case 4: return v & 0x801ffffffffffffful;
    case 5: return (v & 0x800ffffffffffffful) | 1020 + (k >> 4) % 70 << 52;
    default: return v;
    }
}
static void put(unsigned long v) { __write(1, (const char *)&v, 8); }
static void real(double x) { union d r; r.d = x; put(x != x ? 0x7ff8000000000000ul : r.u); }
static void real32(float x) { union f r; r.f = x; put(x != x ? 0x7fc00000u : r.u); }
int main(void) {
    for (int i = 0; i < PAIRS; i++) {
        union d a, b;
        union f p, q;
        a.u = operand(next()); b.u = operand(a.u);
        real(a.d + b.d); real(a.d - b.d); real(a.d * b.d); real(a.d / b.d); real(-a.d);
        put((a.d < b.d) | (a.d <= b.d) << 1 | (a.d > b.d) << 2 | (a.d >= b.d) << 3
            | (a.d == b.d) << 4 | (a.d != b.d) << 5 | !a.d << 6 | (a.d && b.d) << 7
            | (a.d > b.d ? 256 : 0) | (_Bool)a.d << 9);
        p.f = (float)a.d; q.f = (float)b.d;
        real32(p.f); real32(q.f);
        if (i & 1) p.u = (unsigned)next();
        if (i & 2) q.u = p.u & 0xff800000u ^ (unsigned)(next() >> 40);
        real32(p.f + q.f); real32(p.f - q.f); real32(p.f * q.f); real32(p.f / q.f); real(p.f);
        put((p.f < q.f) | (p.f <= q.f) << 1 | (p.f > q.f) << 2 | (p.f >= q.f) << 3
            | (p.f == q.f) << 4 | (p.f != q.f) << 5);
        long v = (long)next() >> next() % 64;
        unsigned long u = next() >> next() % 64;
        real(v); real(u); real32(v); real32(u); real((int)v); real32((unsigned)v);
        put((long)a.d); put((unsigned long)a.d); put((long)p.f); put((int)(short)i * 0.5 + 1);
    }
    return 0;
}
";

const SPECIAL: [u64; 20] = [
    0,
    1,
    2,
    0x000f_ffff_ffff_ffff,
    0x0010_0000_0000_0000,
    0x7fef_ffff_ffff_ffff,
    0x7ff0_0000_0000_0000,
    0x7ff8_0000_0000_0000,
    0x3ff0_0000_0000_0000,
    0x3fef_ffff_ffff_ffff,
    0x3ff0_0000_0000_0001,
    0x4340_0000_0000_0000,
    0x43e0_0000_0000_0000,
    0x43f0_0000_0000_0000,
    // Around the ends of `float`.
    0x36a0_0000_0000_0000,
    0x47ef_ffff_e000_0000,
    0x47ef_ffff_f000_0000,
    0x3810_0000_0000_0000,
    0x380f_ffff_ffff_ffff,
    0x3ca0_0000_0000_0000,
];

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(2_685_821_657_736_338_717)
    }

    fn operand(&mut self, near: u64) -> u64 {
        let (v, k) = (self.next(), self.next() >> 40);
        match k % 7 {
            0 => SPECIAL[(k >> 3) as usize % SPECIAL.len()] | (k >> 16 & 1) << 63,
            1 => {
                let e = (near >> 52).wrapping_add((k >> 4) % 120).wrapping_sub(60) & 0x7ff;
                v & 0x800f_ffff_ffff_ffff | e << 52
            }
            2 => near ^ 1 << ((k >> 4) % 64),
            3 => near ^ v >> ((k >> 4) % 60),
            4 => v & 0x801f_ffff_ffff_ffff,
            5 => v & 0x800f_ffff_ffff_ffff | (1020 + (k >> 4) % 70) << 52,
            _ => v,
        }
    }
}

fn real(x: f64) -> u64 {
    if x.is_nan() {
        0x7ff8 << 48
    } else {
        x.to_bits()
    }
}

fn real32(x: f32) -> u64 {
    if x.is_nan() {
        0x7fc0_0000
    } else {
        x.to_bits().into()
    }
}

/// What the program writes, computed by the host.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::many_single_char_names
)]
fn expected() -> Vec<(u64, u64, u64)> {
    fn order<T: PartialOrd + Copy>(a: T, b: T) -> u64 {
        [a < b, a <= b, a > b, a >= b, a == b, a != b]
            .iter()
            .enumerate()
            .map(|(i, &yes)| u64::from(yes) << i)
            .sum()
    }
    let mut r = Random(88_172_645_463_325_252);
    let mut out = Vec::new();
    for i in 0..PAIRS {
        let near = r.next();
        let x = r.operand(near);
        let y = r.operand(x);
        let (a, b) = (f64::from_bits(x), f64::from_bits(y));
        let (mut p, mut q) = (a as f32, b as f32);
        let mut line = vec![real(a + b), real(a - b), real(a * b), real(a / b), real(-a)];
        line.push(
            order(a, b)
                | u64::from(a == 0.0) << 6
                | u64::from(a != 0.0 && b != 0.0) << 7
                | u64::from(a > b) << 8
                | u64::from(a != 0.0) << 9,
        );
        line.extend([real32(p), real32(q)]);
        if i & 1 != 0 {
            p = f32::from_bits(r.next() as u32);
        }
        if i & 2 != 0 {
            q = f32::from_bits(p.to_bits() & 0xff80_0000 ^ (r.next() >> 40) as u32);
        }
        line.extend([real32(p + q), real32(p - q), real32(p * q), real32(p / q)]);
        line.extend([real(p.into()), order(p, q)]);
        let v = r.next() as i64;
        let v = v >> (r.next() % 64);
        let u = r.next();
        let u = u >> (r.next() % 64);
        line.extend([
            real(v as f64),
            real(u as f64),
            real32(v as f32),
            real32(u as f32),
        ]);
        line.extend([real(f64::from(v as i32)), real32(v as u32 as f32)]);
        // Rust and the runtime agree on values out of range, but for NaN,
        // which gives the largest integer here (spec §11.1).
        let whole = |x: f64| if x.is_nan() { i64::MAX } else { x as i64 };
        line.push(whole(a) as u64);
        line.push(if a.is_nan() { u64::MAX } else { a as u64 });
        line.push(whole(p.into()) as u64);
        line.push(i / 2 + 1);
        out.extend(line.into_iter().map(|v| (x, y, v)));
    }
    out
}

fn run(src: &str) -> Vec<u8> {
    let (image, _) = build(&[Input::C("t.c".into(), src.into())], &Options::default())
        .unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let env = MinimalEnv::new(&b""[..], Vec::new(), Vec::new());
    let mut machine = Machine::boot(Config::default(), &image, env).unwrap();
    assert_eq!(machine.run(Some(500_000_000)).unwrap(), Stop::Exit(0));
    machine.into_env().into_inner().1
}

#[test]
fn every_operator_agrees_with_the_host() {
    let special: Vec<String> = SPECIAL.iter().map(|v| format!("{v}ul")).collect();
    let src = PROGRAM
        .replace("SPECIAL }", &format!("{} }}", special.join(", ")))
        .replace("PAIRS", &PAIRS.to_string());
    let out = run(&src);
    let want = expected();
    assert_eq!(out.len(), 8 * want.len());
    for (i, (got, (x, y, v))) in out.chunks_exact(8).zip(want).enumerate() {
        let got = u64::from_le_bytes(got.try_into().unwrap());
        assert_eq!(
            got,
            v,
            "result {} of {x:#018x} and {y:#018x}: {got:#x}, not {v:#x}",
            i % 24
        );
    }
}

/// Constants that the compiler computes are what the program computes, and
/// the ways to write one.
#[test]
fn constants() {
    let out = run(r#"
#include <float.h>
#include <stdarg.h>
#include <triune.h>
static void say(int ok) { __write(1, ok ? "1" : "0", 1); }
static double sum(int n, ...) {
    va_list ap;
    double s = 0;
    va_start(ap, n);
    while (n-- > 0) s += va_arg(ap, double);
    va_end(ap);
    return s;
}
static double table[] = { 1, .5, 1e3, 0x1.8p1, 'a', -0.0 };
static float narrow = 0.1;
struct point { double x; float y; } origin = { 1.5, -2 };
static struct point moved(struct point p, double by) { p.x += by; p.y *= 2; return p; }
int main(void) {
    volatile double tenth = 0.1, three = 3;
    volatile float f = 0.1f;
    say(tenth * three == 0.1 * 3 && 0.1 * 3 != 0.3);
    say(1 / three == 1 / 3.0 && 1.0 / 0 > DBL_MAX && 0.0 / 0 != 0.0 / 0);
    say(f == 0.1f && f != 0.1 && narrow == f && (double)f == 0.1f);
    say(16777217.0f == 16777216.0f && 16777217.0 != 16777216.0);
    say(table[0] + table[1] == 1.5 && table[2] == 1000 && table[3] == 3 && table[4] == 97);
    say(1 / table[5] < 0 && table[5] == 0);
    say(sizeof 1.0 == 8 && sizeof 1.0f == 4 && sizeof 1.0L == 8 && sizeof (1.0f + 1) == 4);
    say(sum(3, 1.5, 2.5f, (double)4) == 8);
    struct point p = moved(origin, 0.25);
    say(p.x == 1.75 && p.y == -4 && origin.y == -2);
    int n = 7; n *= 1.5; say(n == 10);
    double d = 1; d++; ++d; d--; say(d == 2 && d-- == 2 && d == 1);
    float g = 1; g += 0x1p-30; say(g == 1);
    /* Digits that do not fit are rounded, and a tie goes to the even one. */
    say(0x1.00000000000008p0 == 1 && 0x1.000000000000081p0 == 1 + DBL_EPSILON);
    say(0x1.00000000000018p0 == 1 + 2 * DBL_EPSILON && 0x123456789abcdef01p-4 == 0x123456789abcdfp8);
    say(0x1.000001p0f == 1 && 0x1.fffffep127f == FLT_MAX && 0x0.8p-1074 == 0 && 0x0.81p-1074 > 0);
    say((int)-2.9 == -2 && (unsigned char)200.7 == 200 && (long)1e18 == 1000000000000000000l);
    say((tenth ? 1 : 0) && !(tenth - tenth) && (0.0 || tenth) && !(0.0 && tenth));
    int turns = 0; for (double x = 1; x; x /= 2) turns++; say(turns == 1075);
    say(DBL_EPSILON + 1 > 1 && DBL_EPSILON / 2 + 1 == 1 && FLT_MAX * 2 > FLT_MAX);
    say((n ? 1 : 2.5) == 1 && sizeof(n ? 1 : 2.5) == 8);
    say((double)(__trit)-1 == -1 && (__tword)-2.5 == -2);
    return 0;
}
"#);
    assert_eq!(String::from_utf8(out).unwrap(), "1".repeat(21));
}

#[test]
fn what_real_numbers_cannot_do() {
    for (body, want) in [
        ("return 1.5 % 2;", "needs integers"),
        ("double d = 1; return d << 1;", "must be integers"),
        ("double d = 1; return ~d;", "integer type"),
        ("double d = 1; switch (d) { } return 0;", "integer"),
        ("double d = 1; int *p = (int *)d; return 0;", "cannot cast"),
        (
            "double d = 1; __tword t = 1; return d + t > 0;",
            "do not mix",
        ),
        ("int a[3]; return a[1.0];", "integer"),
        ("return 1.5q;", "bad floating constant"),
        ("return 0x1.8;", "bad floating constant"),
    ] {
        let src = format!("int main(void) {{ {body} }}");
        let e = build(&[Input::C("t.c".into(), src)], &Options::default())
            .expect_err(body)
            .join("\n");
        assert!(e.contains(want), "{body}: {e}");
    }
}
