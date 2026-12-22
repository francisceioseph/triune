//! Ternary reals in Tri-C (spec §11.7, ADR-0104): programs compiled by tricc and
//! run on TVM. What a conversion must give comes from `tisa::real`, which is
//! checked against the host's own numbers.

use core::fmt::Write as _;

use tisa::real::{self, F54, Format};
use tricc::{Input, Options, build};
use tvm::env::MinimalEnv;
use tvm::machine::{Config, Machine, Stop};

/// Compiles and runs `src`, returning the exit status and the numbers it writes.
fn run(src: &str) -> (u8, Vec<i64>) {
    let text = format!("{TOOLS}\n{src}");
    let (image, _) = build(&[Input::C("t.c".into(), text)], &Options::default())
        .unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let env = MinimalEnv::new(&b""[..], Vec::new(), Vec::new());
    let mut machine = Machine::boot(Config::default(), &image, env).unwrap();
    let stop = machine.run(Some(400_000_000)).unwrap();
    let (_, out, _) = machine.into_env().into_inner();
    let out = String::from_utf8(out).unwrap();
    let Stop::Exit(status) = stop else {
        panic!("stopped with {stop:?}, output {out:?}");
    };
    let numbers = out.split_whitespace().map(|n| n.parse().unwrap()).collect();
    (status, numbers)
}

/// Runs statements that `CHECK` what must be true; the status is the line of the
/// first that is not.
fn check(functions: &str, body: &str) {
    let src = format!("{functions}\n#line 1\nint main(void) {{\n{body}\nreturn 0; }}");
    assert_eq!(run(&src).0, 0, "a line in main, more 1:\n{body}");
}

const TOOLS: &str = r#"
#include <triune.h>
#include <stdarg.h>
static void put(long v) {
    char buf[24]; int n = 0;
    int minus = v < 0;
    unsigned long u = minus ? -(unsigned long)v : v;
    do { buf[n++] = (char)('0' + u % 10); u /= 10; } while (u);
    if (minus) buf[n++] = '-';
    while (n) __write(1, &buf[--n], 1);
    __write(1, " ", 1);
}
union real { __tdouble x; __tword w[2]; };
/* The compiler cannot see what comes out of these. */
static __tdouble hide(__tdouble x) { static volatile __tdouble v; v = x; return v; }
static __tfloat hidef(__tfloat x) { static volatile __tfloat v; v = x; return v; }
#define CHECK(c) if (!(c)) return __LINE__ % 250 + 1
"#;

#[test]
fn literals_and_sizes() {
    check(
        "static __tfloat table[3] = {1, 0.1tf, -2.5tf}; static const __tdouble third = 1.0t / 3;
         struct mixed { char c; __tdouble d; __tfloat f; };",
        "CHECK(sizeof(__tfloat) == 3 && sizeof(__tdouble) == 6 && _Alignof(__tdouble) == 3);
         CHECK(sizeof(struct mixed) == 12);
         CHECK(sizeof 0.1t == 6 && sizeof 0.1tf == 3 && sizeof 0t1.T == 6 && sizeof 0t1.Tf == 3);
         CHECK(0t1.T * 3 == 2.0t && 0t1p-3 * 27 == 1.0t && 0t1Tp2 == 18.0t);
         CHECK(hide(0t1.T) == hide(2.0t) / 3 && hide(1e3t) == 1000);
         CHECK(table[0] == 1 && table[1] == hidef(0.1tf) && table[2] + 2.5tf == 0);
         CHECK(third == hide(1.0t) / 3);
         CHECK(0t1T0 == 6);
         CHECK(sizeof(0.1tf + 1) == 3 && sizeof(0.1tf + 0.1t) == 6);",
    );
}

#[test]
fn operators() {
    check(
        "",
        "__tdouble a = hide(7.0t), b = hide(2.0t), z = hide(0.0t);
         CHECK(a + b == 9 && a - b == 5 && a * b == 14 && a / b == 3.5t);
         CHECK(-a == -7 && +a == 7 && !a == 0 && !z == 1 && (a && !z) && (z || a));
         CHECK((a > b) && (a >= b) && !(a < b) && !(a <= b) && a != b && !(a == b));
         CHECK(a ? 1 : 0); CHECK(z ? 0 : 1);
         __tdouble nan = z / z, inf = a / z;
         CHECK(nan != nan && !(nan == nan) && !(nan < a) && !(nan > a) && !(nan <= a) && !(nan >= a));
         CHECK(!(a < nan || a > nan || a <= nan || a >= nan || a == nan) && a != nan);
         CHECK(inf > a && -inf < a && inf == inf && inf - inf != inf - inf);
         CHECK(nan ? 1 : 0);
         a += 1; CHECK(a == 8); a -= b; CHECK(a == 6); a *= 2; CHECK(a == 12); a /= 5; CHECK(a == 2.4t);
         __tdouble c = a++; CHECK(c == 2.4t && a == 3.4t); c = --a; CHECK(c == 2.4t && c == a);
         __tfloat f = hidef(1); f /= 7; CHECK(f == 1.0tf / 7 && f != 1.0t / 7);
         CHECK((__tfloat)(1.0t / 7) == f && (__tdouble)f != hide(1) / 7);
         int n = 0; for (__tdouble x = 0; x < 1; x += 0.25t) n++; CHECK(n == 4);
         __tdouble big = a > b ? a : 1; CHECK(big == 2.4t); big = a < b ? a : 1; CHECK(big == 1);
         _Bool yes = (_Bool)hide(0.1t); CHECK(yes == 1); yes = (_Bool)z; CHECK(yes == 0);
         f = hidef(0.5tf); f += 1; f++; CHECK(f == 2.5tf);",
    );
}

/// The compiler computes a constant as the machine would.
#[test]
fn constants_are_what_the_machine_computes() {
    let texts = [
        "0.1",
        "3.7",
        "1e30",
        "7e-20",
        "123456789.0",
        "0.0",
        "1e2300",
        "1e-2300",
    ];
    let mut body = String::new();
    for (i, a) in texts.iter().enumerate() {
        for b in &texts[i..] {
            for (suffix, hide) in [("t", "hide"), ("tf", "hidef")] {
                for op in ["+", "-", "*", "/"] {
                    let _ = writeln!(
                        body,
                        "{{ __tdouble k = {a}{suffix} {op} {b}{suffix}, \
                         v = {hide}({a}{suffix}) {op} {hide}({b}{suffix}); \
                         CHECK(k == v || k != k && v != v); }}"
                    );
                }
                for op in ["<", "<=", "==", "!="] {
                    let _ = writeln!(
                        body,
                        "CHECK(({a}{suffix} {op} {b}{suffix}) == ({hide}({a}{suffix}) {op} {hide}({b}{suffix})));"
                    );
                }
            }
        }
    }
    let src = format!("int main(void) {{ {body} return 0; }}");
    assert_eq!(run(&src).0, 0);
}

/// More live values than there are registers, of both classes, and across calls.
/// The reals are integers and a third, so every sum is exact.
#[test]
fn more_values_than_registers() {
    let n = 40;
    let mut body = String::new();
    for i in 0..n {
        let _ = writeln!(
            body,
            "__tdouble x{i} = hide({i} + 0t1p-1); int k{i} = (int)hide({i});"
        );
    }
    let sum = |t: &str, by: &str| {
        (0..n)
            .map(|i| {
                format!(
                    "{t}{i} * {by}{}",
                    if by == "w" {
                        String::new()
                    } else {
                        i.to_string()
                    }
                )
            })
            .collect::<Vec<_>>()
            .join(" + ")
    };
    // Without a call between, and with one.
    let _ = writeln!(body, "__tdouble w = 1; __tdouble s = {};", sum("x", "k"));
    let _ = writeln!(
        body,
        "CHECK(s == {}.0t);",
        (0..n).map(|i| i * i).sum::<i32>() + (0..n).sum::<i32>() / 3
    );
    let _ = writeln!(
        body,
        "touch(); w = hide(3); CHECK({} == {});",
        sum("x", "w"),
        3 * (0..n).sum::<i32>() + n
    );
    let _ = writeln!(
        body,
        "int t = {}; CHECK(t == {});",
        sum("k", "k"),
        (0..n).map(|i| i * i).sum::<i32>()
    );
    check(
        // It uses the registers that a call may change, and some that it must keep.
        "static void touch(void) {
            __tdouble a = hide(9), b = hide(8), c = hide(7), d = hide(6);
            hide(a * b + c * d); hide(a + b + c + d);
         }",
        &body,
    );
}

/// Two values that change places at the end of a loop, and three in a circle.
#[test]
fn values_that_change_places() {
    check(
        "",
        "__tdouble a = hide(1), b = hide(2), c = hide(3);
         for (int i = 0; i < 4; i++) { __tdouble t = a; a = b; b = c; c = t; }
         CHECK(a == 2 && b == 3 && c == 1);
         for (int i = 0; i < 5; i++) { __tdouble t = a; a = b; b = t; }
         CHECK(a == 3 && b == 2);
         __tdouble p = 0, q = 1;
         for (int i = 0; i < 60; i++) { __tdouble t = p + q; p = q; q = t; }
         CHECK(p == 1548008755920.0t);",
    );
}

#[test]
fn arguments_and_results() {
    check(
        "typedef __tdouble D; typedef __tfloat F;
         static D many(int i, D a, F b, long l, D c, F d, D e, F f, D g, F h, int j, D k, int m, int n, int o) {
             return a + 2*b + 3*c + 4*d + 5*e + 6*f + 7*g + 8*h + 9*k + 1000*(i + j + (int)l + 2*m + 3*n + 4*o);
         }
         static D (*volatile pointer)(int, D, F, long, D, F, D, F, D, F, int, D, int, int, int) = many;
         static D fact(D n) { return n < 2 ? 1 : n * fact(n - 1); }
         static F half(F x) { return x / 2; }
         struct point { F x, y; };
         struct body { D mass; struct point at; };
         static struct point turn(struct point p) { struct point q = { -p.y, p.x }; return q; }
         static struct body heavier(struct body b, D by) { b.mass *= by; b.at.x += 1; return b; }
         static D total(int n, ...) {
             va_list ap; va_start(ap, n); D s = 0;
             for (int i = 0; i < n; i++) { s = s * 10 + va_arg(ap, D); s = s * 10 + va_arg(ap, int); }
             va_end(ap); return s;
         }
         static D after(D a, D b, D c, D d, D e, D f, D g, int n, ...) {
             va_list ap; va_start(ap, n); D s = a + b + c + d + e + f + g;
             for (int i = 0; i < n; i++) s = s * 10 + va_arg(ap, D);
             s = s * 10 + va_arg(ap, int);
             va_end(ap); return s;
         }",
        "CHECK(pointer(1, 1, 2, 3, 3, 4, 5, 6, 7, 8, 5, 9, 6, 7, 8) == 285 + 1000 * (9 + 12 + 21 + 32));
         CHECK(many(1, 1, 2, 3, 3, 4, 5, 6, 7, 8, 5, 9, 6, 7, 8) == 285 + 1000 * (9 + 12 + 21 + 32));
         CHECK(fact(20) == 2432902008176640000.0t && fact(20) == 2432902008176640000l);
         CHECK(half(3) == 1.5tf);
         struct point p = turn((struct point){ 1, 2 }); CHECK(p.x == -2 && p.y == 1);
         struct body b = heavier((struct body){ 2.5t, { 1, 2 } }, 2);
         CHECK(b.mass == 5 && b.at.x == 2 && b.at.y == 2);
         CHECK(total(4, 1.0t, 2, 3.0tf, 4, hide(5), 6, hidef(7), 8) == 12345678);
         CHECK(after(1, 1, 1, 1, 1, 1, 1, 3, 2.0t, 3.0tf, hide(4), 5) == 72345);
         CHECK(after(1, 1, 1, 1, 1, 1, hide(1), 0, 5) == 75);",
    );
}

#[test]
fn integers() {
    check(
        "",
        "volatile int i = -2147483647 - 1; volatile unsigned u = 4294967295u;
         volatile long l = -9223372036854775807l - 1; volatile unsigned long ul = 18446744073709551615ul;
         volatile __tword w = 3812798742493; volatile signed char c = -5;
         __tdouble d = i; CHECK(d == -2147483648.0t); d = u; CHECK(d == 4294967295.0t);
         d = l; CHECK(d == -9223372036854775808.0t); d = ul; CHECK(d == 18446744073709551615.0t);
         d = w; CHECK(d == 3812798742493.0t && (__tword)d == w); d = c; CHECK(d == -5);
         CHECK((long)hide(-9223372036854775808.0t) == l && (unsigned long)hide(18446744073709551615.0t) == ul);
         CHECK((int)hide(-7.9t) == -7 && (int)hide(7.9t) == 7 && (unsigned)hide(4294967295.5t) == u);
         CHECK((long)hide(-123456789012345.75t) == -123456789012345l);
         CHECK((unsigned long)hide(9223372036854775809.0t) == 9223372036854775809ul);
         CHECK((long)hide(1e30t) == 9223372036854775807l && (long)hide(-1e30t) == l && (unsigned long)hide(-1) == 0);
         CHECK((unsigned long)hide(1e30t) == ul && (long)(hide(0) / hide(0)) == 9223372036854775807l);
         CHECK((__tword)hide(1e30t) == 3812798742493 && (char)hide(65.5t) == 'A');
         __tfloat f = (__tfloat)l; CHECK(f == (__tfloat)-9223372036854775808.0t);
         f = (__tfloat)ul; CHECK(f == (__tfloat)18446744073709551615.0t);
         f = i; CHECK(f == (__tfloat)-2147483648.0t);
         f = (__tfloat)w; CHECK(f == (__tfloat)3812798742493.0t);
         CHECK((long)hide(-9223372036854775808.0t) == (long)-9223372036854775808.0t);
         CHECK((int)1e30t == (int)hide(1e30t) && (int)(0.0t / 0.0t) == (int)(hide(0) / hide(0)));
         CHECK((unsigned)-1.5t == (unsigned)hide(-1.5t) && (unsigned char)300.0t == (unsigned char)hide(300));",
    );
}

/// A generator of 64 bits (splitmix64).
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

fn words(x: F54) -> [i64; 2] {
    let (high, low) = x.to_words();
    [low.value(), high.value()]
}

fn array(ty: &str, name: &str, values: &[String]) -> String {
    format!("static {ty} {name}[] = {{ {} }};\n", values.join(", "))
}

/// Binary numbers of every size, the ends among them, become ternary and come back.
#[test]
fn from_binary() {
    let mut r = Random(1);
    let mut bits: Vec<u64> = [
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.1,
        0.5,
        1.5,
        f64::MAX,
        f64::MIN,
        f64::MIN_POSITIVE,
        5e-324,
        -5e-324,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        4_503_599_627_370_497.5,
        9_007_199_254_740_993.0,
    ]
    .map(f64::to_bits)
    .into();
    bits.push(f64::MIN_POSITIVE.to_bits() - 1);
    for i in 0..300 {
        let v = r.next();
        // Any number, or one near 1, whose powers of 2 are found in another way.
        bits.push(if i % 3 == 0 {
            v % (200 << 52) + (923 << 52)
        } else {
            v
        });
    }
    // Where the two ways meet.
    for e in (945..960).chain(1035..1050) {
        bits.push(e << 52 | r.next() >> 12);
    }
    let src = array(
        "unsigned long",
        "bits",
        &bits.iter().map(|b| format!("{b}ul")).collect::<Vec<_>>(),
    ) + &format!(
        "union both {{ double d; unsigned long b; }};
             union single {{ float f; unsigned b; }};
             int main(void) {{
                 for (int i = 0; i < {}; i++) {{
                     union both u; u.b = bits[i];
                     union real x; x.x = (__tdouble)u.d; put((long)x.w[0]); put((long)x.w[1]);
                     u.d = (double)x.x; put((long)u.b);
                     union single s; s.f = (float)x.x; put((long)s.b);
                     x.x = (__tfloat)u.d; put((long)x.w[0]); put((long)x.w[1]);
                     x.x = (__tdouble)s.f; put((long)x.w[1]);
                 }}
                 return 0;
             }}",
        bits.len()
    );
    let (status, out) = run(&src);
    assert_eq!((status, out.len()), (0, 7 * bits.len()));
    for (b, o) in bits.iter().zip(out.chunks(7)) {
        let v = f64::from_bits(*b);
        let x = real::from_f64(v);
        let small = real::to_f32(x);
        let nan = |bits: u64, wide: u64| if v.is_nan() { wide } else { bits };
        // There is one zero.
        let back = nan(if v == 0.0 { 0 } else { *b }, 0x7ff8 << 48);
        let single = nan(small.to_bits().into(), 0x7fc0_0000);
        let expected = [
            words(x)[0],
            words(x)[1],
            back as i64,
            single as i64,
            words(x.cut(Format::F27))[0],
            words(x.cut(Format::F27))[1],
            words(real::from_f64(small.into()))[1],
        ];
        assert_eq!(o, expected, "{v:e}, {b:#x}");
    }
}

/// Ternary numbers become the nearest binary ones.
#[test]
fn to_binary() {
    let mut r = Random(2);
    let mut numbers = vec![F54::ZERO, F54::INFINITY, -F54::INFINITY, F54::NAN];
    let number = |v: i128, place: i32| {
        real::parse(&format!("0t1p{place}"), Format::F54)
            .map(|p| real::mul(real::from_integer(v, Format::F54), p, Format::F54))
            .unwrap()
    };
    for i in 0..300 {
        let m = i128::from(r.next() as i64) * 300 + i128::from(r.next() % 300);
        // The exponents of a double, of a float, or any.
        let range = [1400, 200, 9000][i % 3];
        numbers.push(number(m, (r.next() % range) as i32 - range as i32 / 2 - 45));
    }
    for _ in 0..60 {
        // Halfway between two doubles, or two floats, and next to it.
        let odd = i128::from(r.next() >> 11 | 1 << 52) * 2 + 1;
        let odd_float = i128::from(r.next() >> 40 | 1 << 23) * 2 + 1;
        for v in [odd, odd_float] {
            numbers.push(real::from_integer(v, Format::F54));
            let near = real::parse("0t1p-20", Format::F54).unwrap();
            numbers.push(real::add(
                real::from_integer(v, Format::F54),
                near,
                Format::F54,
            ));
        }
    }
    for text in [
        "4.9e-324",
        "2.4e-324",
        "2.5e-324",
        "1.7976931348623158e308",
        "1.7976931348623159e308",
        "1.401298464324817e-45",
        "7.006e-46",
        "7.007e-46",
        "3.4028235677973366e38",
        "3.4028235e38",
        "2.2250738585072011e-308",
        "1.1754943e-38",
        "0.99999999999999999",
        "0.99999999",
    ] {
        numbers.push(real::parse(text, Format::F54).unwrap());
    }
    let list: Vec<String> = numbers
        .iter()
        .flat_map(|x| words(*x))
        .map(|w| w.to_string())
        .collect();
    let src = array("__tword", "from", &list)
        + &format!(
            "union both {{ double d; unsigned long b; }};
             union single {{ float f; unsigned b; }};
             int main(void) {{
                 for (int i = 0; i < {}; i++) {{
                     union real x; x.w[0] = from[2 * i]; x.w[1] = from[2 * i + 1];
                     union both u; u.d = (double)x.x; put((long)u.b);
                     union single s; s.f = (float)x.x; put((long)s.b);
                     put((long)x.x); put((long)(unsigned long)x.x);
                 }}
                 return 0;
             }}",
            numbers.len()
        );
    let (status, out) = run(&src);
    assert_eq!((status, out.len()), (0, 4 * numbers.len()));
    for (x, o) in numbers.iter().zip(out.chunks(4)) {
        let (d, f) = (real::to_f64(*x), real::to_f32(*x));
        let whole = real::to_integer(*x).unwrap_or(1 << 100);
        let expected = [
            d.to_bits() as i64,
            f.to_bits().into(),
            whole.clamp(i64::MIN.into(), i64::MAX.into()) as i64,
            whole.clamp(0, u64::MAX.into()) as u64 as i64,
        ];
        assert_eq!(o, expected, "{x:?}, {d:e}");
    }
}

#[test]
fn what_needs_a_cast() {
    let refused = |body: &str| {
        let src = format!(
            "void f(__tfloat f, __tdouble d, float g, double h, long l, __tword w, int i) {{ {body} }} int main(void) {{ return 0; }}"
        );
        match build(&[Input::C("t.c".into(), src)], &Options::default()) {
            Err(e) => e.join("\n"),
            Ok(_) => panic!("accepted: {body}"),
        }
    };
    for body in [
        "f = d;",
        "f = l;",
        "f = w;",
        "i = d;",
        "l = d;",
        "w = f;",
        "f += d;",
        "i += f;",
        "f = 0.1t;",
        "f + l;",
    ] {
        assert!(refused(body).contains("write"), "{body}: {}", refused(body));
    }
    for body in [
        "d = h;",
        "h = d;",
        "g = f;",
        "d + h;",
        "f < g;",
        "i ? f : g;",
        "d % 2;",
        "d & 1;",
        "~d;",
        "d << 1;",
        "switch (d) {}",
        "(char *)d;",
        "int a[(int)d]; a[d];",
        "d = 0.1_0t;",
    ] {
        refused(body);
    }
}
