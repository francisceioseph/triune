//! C programs compiled by tricc, assembled and linked with the runtime, and
//! run on TVM. Each checks its output and exit status.

use tricc::{Input, Options, build};
use tvm::env::MinimalEnv;
use tvm::machine::{Config, Machine, Stop};

/// Compiles and runs `src`, returning the exit status and standard output.
fn run(src: &str) -> (u8, String) {
    let (image, _) = build(&[Input::C("t.c".into(), src.into())], &Options::default())
        .unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let env = MinimalEnv::new(&b""[..], Vec::new(), Vec::new());
    let mut machine = Machine::boot(Config::default(), &image, env).unwrap();
    let stop = machine.run(Some(50_000_000)).unwrap();
    let (_, out, _) = machine.into_env().into_inner();
    match stop {
        Stop::Exit(s) => (s, String::from_utf8(out).unwrap()),
        other => panic!(
            "stopped with {other:?}, output {:?}",
            String::from_utf8_lossy(&out)
        ),
    }
}

fn status(src: &str) -> u8 {
    run(src).0
}

#[test]
fn return_a_constant() {
    assert_eq!(status("int main(void) { return 42; }"), 42);
}

/// A tiny printf for the tests, built on the runtime's `__write`.
const PRINT: &str = r"
#include <triune.h>
#include <stdarg.h>
static void putc_(char c) { __write(1, &c, 1); }
static void puts_(const char *s) { while (*s) putc_(*s++); }
static void putu(unsigned long v) {
    char buf[24]; int n = 0;
    do { buf[n++] = (char)('0' + v % 10); v /= 10; } while (v);
    while (n) putc_(buf[--n]);
}
static void putl(long v) { if (v < 0) { putc_('-'); putu(-(unsigned long)v); } else putu(v); }
static void putt(__tword w) {
    char buf[30]; int n = 0;
    if (w == 0) { putc_('0'); return; }
    while (w != 0) {
        __tword d = w % 3;
        if (d == 2 || d == -1) { buf[n++] = 'T'; w = (w + 1) / 3; }
        else if (d == -2 || d == 1) { buf[n++] = '1'; w = (w - 1) / 3; }
        else { buf[n++] = '0'; w = w / 3; }
    }
    while (n) putc_(buf[--n]);
}
static void print(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    for (; *fmt; fmt++) {
        if (*fmt != '%') { putc_(*fmt); continue; }
        fmt++;
        if (*fmt == 'd') putl(va_arg(ap, int));
        else if (*fmt == 'u') putu(va_arg(ap, unsigned));
        else if (*fmt == 'l') { fmt++; if (*fmt == 'u') putu(va_arg(ap, unsigned long)); else putl(va_arg(ap, long)); }
        else if (*fmt == 's') puts_(va_arg(ap, const char *));
        else if (*fmt == 'c') putc_((char)va_arg(ap, int));
        else if (*fmt == 't') putt(va_arg(ap, __tword));
        else putc_(*fmt);
    }
    va_end(ap);
}
";

fn output(body: &str) -> String {
    let (s, out) = run(&format!("{PRINT}\n{body}"));
    assert_eq!(s, 0, "exit status, output {out:?}");
    out
}

#[test]
fn arithmetic_and_loops() {
    assert_eq!(
        status("int main(void) { int s = 0; for (int i = 1; i <= 10; i++) s += i; return s; }"),
        55
    );
    assert_eq!(
        status(
            "int main(void) { int i = 0, n = 0; while (i < 100) { i += 7; if (i % 2) continue; n++; } return n; }"
        ),
        7
    );
    assert_eq!(
        status("int main(void) { int x = -7; return x / 2 + 10 * (x % 2) + 50; }"),
        37
    );
    assert_eq!(
        status("int main(void) { unsigned u = 0; u--; return u == 4294967295u; }"),
        1
    );
    assert_eq!(
        status("int main(void) { int a = 2147483647; a++; return a < 0; }"),
        1
    );
    assert_eq!(
        status("int main(void) { int n = 10; do n--; while (n > 3); return n; }"),
        3
    );
}

#[test]
fn recursion() {
    let src = "int fib(int n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); } int main(void) { return fib(13); }";
    assert_eq!(status(src), 233);
}

#[test]
fn printing() {
    assert_eq!(
        output(
            r#"int main(void) { print("hello %d %s %c%u\n", -42, "world", '!', 7u); return 0; }"#
        ),
        "hello -42 world !7\n"
    );
}

#[test]
fn pointers_and_arrays() {
    let out = output(
        r#"
        static int sum(const int *a, int n) { int s = 0; for (int i = 0; i < n; i++) s += a[i]; return s; }
        static void swap(int *a, int *b) { int t = *a; *a = *b; *b = t; }
        int main(void) {
            int a[5] = {5, 4, 3, 2, 1};
            for (int i = 0; i < 5; i++)
                for (int j = 0; j + 1 < 5 - i; j++)
                    if (a[j] > a[j + 1]) swap(&a[j], &a[j + 1]);
            for (int i = 0; i < 5; i++) print("%d ", a[i]);
            int *p = a + 4, *q = &a[1];
            print("| %d %d %ld\n", sum(a, 5), *p - *q, (long)(p - q));
            return 0;
        }"#,
    );
    assert_eq!(out, "1 2 3 4 5 | 15 3 3\n");
}

#[test]
fn strings_and_chars() {
    let out = output(
        r#"
        static int len(const char *s) { int n = 0; while (s[n]) n++; return n; }
        char g[] = "global";
        int main(void) {
            char buf[16] = "abc";
            buf[3] = 'd'; buf[4] = 0;
            signed char sc = (signed char)200;
            unsigned char uc = 300;
            print("%s %d %s %d %d %d\n", buf, len(buf), g, (int)sizeof g, sc, uc);
            return 0;
        }"#,
    );
    assert_eq!(out, "abcd 4 global 7 -56 44\n");
}

#[test]
fn structures() {
    let out = output(
        r#"
        struct P { char c; int x; long l; };
        struct S { int a, b; };
        struct Big { int v[5]; };
        static struct S make(int a, int b) { struct S s; s.a = a; s.b = b; return s; }
        static struct Big big(int k) { struct Big r; for (int i = 0; i < 5; i++) r.v[i] = k * i; return r; }
        static int total(struct Big b) { int s = 0; for (int i = 0; i < 5; i++) s += b.v[i]; return s; }
        static int add(struct S s) { return s.a + s.b; }
        struct P g_p = {'x', 7, -9};
        int main(void) {
            struct P p = {'a', 1, 2};
            struct P *pp = &p;
            pp->x += 40;
            struct S s = make(3, 4);
            struct Big b = big(2);
            print("%c %d %ld %d %d %d %c %ld %d\n", p.c, p.x, pp->l, add(s), total(b), (int)sizeof(struct P), g_p.c, g_p.l, b.v[4]);
            return 0;
        }"#,
    );
    assert_eq!(out, "a 41 2 7 20 16 x -9 8\n");
}

#[test]
fn globals_and_statics() {
    let out = output(
        r#"
        int counter;
        int table[4] = {1, 2, 3};
        const char *names[] = {"zero", "one", "two"};
        static int next(void) { static int n = 10; return n++; }
        int main(void) {
            counter += 5;
            next(); next();
            print("%d %d %d %s %d %d\n", counter, table[2], table[3], names[1], next(), (int)(sizeof names / sizeof names[0]));
            return 0;
        }"#,
    );
    assert_eq!(out, "5 3 0 one 12 3\n");
}

#[test]
fn switch_and_goto() {
    let out = output(
        r#"
        static const char *name(int n) {
            switch (n) {
            case 1: return "one";
            case 2: case 3: return "two or three";
            case -5: return "minus five";
            case 100: return "hundred";
            default: return "other";
            }
        }
        int main(void) {
            int fall = 0;
            switch (2) { case 1: fall += 1; case 2: fall += 2; case 3: fall += 3; break; case 4: fall += 4; }
            int i = 0;
        again:
            if (++i < 5) goto again;
            print("%s,%s,%s,%s,%s,%s %d %d\n", name(1), name(3), name(-5), name(100), name(7), name(0), fall, i);
            return 0;
        }"#,
    );
    assert_eq!(out, "one,two or three,minus five,hundred,other,other 5 5\n");
}

#[test]
fn long_arithmetic() {
    let out = output(
        r#"
        int main(void) {
            long a = 4000000000L, b = -3;
            unsigned long u = 18446744073709551615UL;
            long m = a * a;
            print("%ld %ld %ld %lu %lu\n", a + b, a * b, a / b, u, u + 2);
            print("%ld %ld %ld\n", m, m / 7, m % 1000003);
            print("%lu %ld %ld\n", u / 10, -9223372036854775807L - 1, (long)(int)a);
            print("%ld %ld %lu %ld\n", 1L << 40, -(1L << 40) >> 3, u >> 60, (long)(a < b) + (long)(u > 5) * 10);
            long long x = 123456789012345LL;
            print("%ld %d\n", x % 1000000, (int)(x >> 32));
            return 0;
        }"#,
    );
    assert_eq!(
        out,
        "3999999997 -12000000000 -1333333333 18446744073709551615 1\n\
         16000000000000000000 2285714285714285714 0\n"
            .replace("16000000000000000000 2285714285714285714 0", &{
                // The product wraps to 64 bits.
                let m = (4_000_000_000_i128 * 4_000_000_000) as i64;
                format!("{} {} {}", m, m / 7, m % 1_000_003)
            })
            + "1844674407370955161 -9223372036854775808 -294967296\n"
            + &format!("1099511627776 {} 15 10\n", -(1_i64 << 40) >> 3)
            + &format!(
                "{} {}\n",
                123_456_789_012_345_i64 % 1_000_000,
                (123_456_789_012_345_i64 >> 32) as i32
            )
    );
}

#[test]
fn ternary_types() {
    let out = output(
        r#"
        int main(void) {
            __tword a = 0t1T0, b = 0h1Z;
            __tryte t = 9841;
            __trit k = 1;
            t = t + 1;
            k = k + 1;
            print("%t %t %t %t %t %t\n", a, b, a & b, a | b, a ^ b, ~a);
            print("%t %t %t %d %d\n", a << 2, b >> 1, (__tword)t, (int)t, (int)k);
            print("%t %t %d\n", __builtin_tmul(a, b), __builtin_tcons(a, b), (int)(a * b));
            __tword big = (__tword)4000000000L * 1000;
            print("%d %ld\n", (int)(a < b), (long)big);
            return 0;
        }"#,
    );
    let big = 4_000_000_000_000_i128 - 7_625_597_484_987; // wrapped to 27 trits
    assert_eq!(
        out,
        format!("1T0 100T TT 1100 11TT T10\n1T000 100 TTTTTTTTT -9841 -1\n0 0 156\n1 {big}\n")
    );
}

#[test]
fn function_pointers_and_many_arguments() {
    let out = output(
        r#"
        static int add(int a, int b) { return a + b; }
        static int mul(int a, int b) { return a * b; }
        static long eight(int a, long b, int c, long d, int e, int f, long g) {
            return a + b + c + d + e + f + g;
        }
        int main(void) {
            int (*ops[2])(int, int) = {add, mul};
            int r = 0;
            for (int i = 0; i < 2; i++) r = r * 100 + ops[i](6, 7);
            print("%d %ld\n", r, eight(1, 2, 3, 4, 5, 6, 7000000000L));
            return 0;
        }"#,
    );
    assert_eq!(out, "1342 7000000021\n");
}

#[test]
fn register_pressure_and_spills() {
    // More values live across calls than there are saved registers.
    let out = output(
        r#"
        static int id(int x) { return x; }
        int main(void) {
            int a = id(1), b = id(2), c = id(3), d = id(4), e = id(5), f = id(6), g = id(7),
                h = id(8), i = id(9), j = id(10), k = id(11), l = id(12), m = id(13), n = id(14);
            int s = id(a + b) + id(c + d) + id(e + f) + id(g + h) + id(i + j) + id(k + l) + id(m + n);
            print("%d %d\n", s, a * b + c * d + e * f + g * h + i * j + k * l + m * n);
            return 0;
        }"#,
    );
    assert_eq!(out, "105 504\n");
}

#[test]
fn stack_arguments_and_variadic_pairs() {
    let out = output(
        r#"
        static long f(int a, int b, int c, int d, int e, long x, int g, long y) {
            return a + b + c + d + e + x * 1000 + g + y * 1000000;
        }
        int main(void) {
            // x straddles a5 and the stack (spec §11.5).
            print("%ld\n", f(1, 2, 3, 4, 5, 6, 7, 8));
            print("%d %d %d %d %ld %d %ld %s\n", 1, 2, 3, 4, 5000000000L, 6, -7L, "end");
            return 0;
        }"#,
    );
    assert_eq!(out, "8006022\n1 2 3 4 5000000000 6 -7 end\n");
}

#[test]
fn more_structures() {
    let out = output(r#"
        struct V { int x, y; };
        struct R { struct V a, b; char tag[4]; };
        struct W { long a, b, c; };
        static struct W wsum(struct W p, struct W q) { struct W r = {p.a + q.a, p.b + q.b, p.c + q.c}; return r; }
        static struct V vadd(struct V p, struct V q) { struct V r = {p.x + q.x, p.y + q.y}; return r; }
        struct R rs[2] = {{{1, 2}, {3, 4}, "ab"}, {{5, 6}, {7, 8}, "cd"}};
        int grid[3][4];
        int main(void) {
            struct W w = wsum((struct W){0}, (struct W){0});
            return 0;
        }"#.replace("struct W w = wsum((struct W){0}, (struct W){0});", r#"
            struct W p = {1, 2, 3}, q = {10, 20, 30};
            struct W w = wsum(p, q);
            struct V v = vadd(rs[0].a, rs[1].b);
            struct R copy = rs[1];
            copy.a.x = 99;
            for (int i = 0; i < 3; i++) for (int j = 0; j < 4; j++) grid[i][j] = i * 10 + j;
            print("%ld %ld %ld %d %d %s %d %d %d %d\n", w.a, w.b, w.c, v.x, v.y, copy.tag, copy.a.x, rs[1].a.x,
                  grid[2][3], (int)sizeof grid);"#).as_str());
    assert_eq!(out, "11 22 33 8 10 cd 99 5 23 48\n");
}

#[test]
fn integer_conversions_and_operators() {
    let out = output(
        r#"
        enum color { RED, GREEN = 5, BLUE };
        typedef unsigned short u16;
        int main(void) {
            u16 s = 65535; s += 2;
            char c = 250; c += 10;
            int neg = -17;
            unsigned big = 3000000000u;
            int sh = 3;
            long l = -1;
            print("%d %d %d %d %d\n", s, c, neg >> 2, neg % 5, -neg / 4);
            print("%d %d %d %u\n", big > 5u, neg < (int)big, (neg & 0xFF) | 0x100, big >> sh);
            print("%d %d %d %ld\n", 1 << 31 < 0, (unsigned)neg > 0u, ~neg, (long)(unsigned)l);
            print("%d %d %d %d\n", RED, GREEN, BLUE, (int)sizeof(enum color));
            int x = 5, y = (x++, x * 2);
            int z = x > 3 && y < 20 || 0;
            print("%d %d %d %d %d\n", x, y, z, !x, x ? 7 : 8);
            return 0;
        }"#,
    );
    assert_eq!(
        out,
        "1 4 -5 -2 4\n1 0 495 375000000\n1 1 16 4294967295\n0 5 6 4\n6 12 1 0 7\n"
    );
}

#[test]
fn long_division_and_shifts() {
    let out = output(
        r#"
        int main(void) {
            long a = -1000000000000L, b = 7;
            unsigned long u = 0xFFFFFFFFFFFFFFFFUL;
            int k = 37;
            print("%ld %ld %ld %ld\n", a / b, a % b, a / -b, a % -b);
            print("%lu %lu %lu\n", u / 3, u % 1000, u / 0x100000000UL);
            print("%ld %ld %lu %ld\n", a >> 3, a << 2, u >> k, 1L << k);
            long c = 3;
            switch (c * 1000000000000L) {
            case 3000000000000L: print("big\n"); break;
            default: print("small\n");
            }
            return 0;
        }"#,
    );
    let a: i64 = -1_000_000_000_000;
    let u = u64::MAX;
    assert_eq!(
        out,
        format!(
            "{} {} {} {}\n{} {} {}\n{} {} {} {}\nbig\n",
            a / 7,
            a % 7,
            a / -7,
            a % -7,
            u / 3,
            u % 1000,
            u / 0x1_0000_0000,
            a >> 3,
            a << 2,
            u >> 37,
            1_i64 << 37
        )
    );
}

#[test]
fn ternary_conversions() {
    let out = output(
        r#"
        int main(void) {
            __tryte t = (__tryte)20000;       /* wraps to 9 trits */
            __tword w = (__tword)-5000000000L;
            unsigned u = (unsigned)(__tword)-1;
            __trit s = (__trit)(__tword)5;    /* the low trit of 1TT */
            __tword k = 2;
            print("%d %ld %u %d\n", (int)t, (long)w, u, (int)s);
            print("%t %t %t\n", w / 1000, w % 1000, (__tword)7 << k);
            __tword m = 0t111;
            m *= 0t11;
            print("%t %d %d\n", m, (int)(m > 0), (int)((__tryte)m == m));
            return 0;
        }"#,
    );
    let t = 20000 - 19683;
    assert_eq!(
        out.lines().next().unwrap(),
        format!("{t} -5000000000 4294967295 -1")
    );
    assert_eq!(out.lines().nth(2).unwrap(), "1T0T1 1 1"); // 13 × 4 = 52
}

#[test]
fn binary_values_become_words() {
    // ADR-0049: a binary value of at most 32 bits converts to a word
    // without a cast, keeping its value.
    let out = output(
        r#"
        static __tword less(__tword a, int b) { return a < b; }
        static __tword pick(int c, int i, __tword w) { return c ? i : w; }
        int main(void) {
            int i = -2147483647 - 1;
            unsigned u = 4294967295u;
            __tword w = i;
            w += u;
            unsigned char c = 200;
            __tword x = c * 2;
            print("%t %d %d %d\n", w, (int)less(3, 4), (int)pick(0, 1, 7), (int)x);
            return 0;
        }"#,
    );
    // -2147483648 + 4294967295 = 2147483647, beyond an int but not a word.
    assert_eq!(out, format!("{} 1 7 400\n", trits(2_147_483_647)));
}

#[test]
fn choices_between_constants_become_ternary() {
    // ADR-0060: each constant converts to the ternary type of the target.
    let out = output(
        r#"
        static __trit sign(int i) { return i < 0 ? -1 : i > 0 ? 1 : 0; }
        static int twice(__tryte t) { return (int)t * 2; }
        int main(void) {
            __trit t = 0;
            for (int i = -1; i <= 1; i++) {
                t = i == 0 ? 1 : -1;
                print("%d %d %d\n", (int)sign(i), (int)t, twice(i ? 9841 : -9841));
            }
            return 0;
        }"#,
    );
    assert_eq!(out, "-1 -1 19682\n0 1 -19682\n1 -1 19682\n");
}

/// The balanced-ternary digits of `v`, as `%t` prints them.
fn trits(mut v: i64) -> String {
    let mut digits = Vec::new();
    while v != 0 {
        let r = v.rem_euclid(3);
        let (d, carry) = match r {
            0 => ('0', 0),
            1 => ('1', 0),
            _ => ('T', 1),
        };
        digits.push(d);
        v = v.div_euclid(3) + carry;
    }
    if digits.is_empty() {
        digits.push('0');
    }
    digits.iter().rev().collect()
}

#[test]
fn sizes_and_differences_are_32_bits() {
    // ADR-0050: size_t is unsigned int and ptrdiff_t is int.
    let out = output(
        r#"
        #include <stddef.h>
        #include <stdint.h>
        int a[100];
        int main(void) {
            size_t n = sizeof a;
            ptrdiff_t d = &a[3] - &a[90];
            unsigned u = sizeof(long) - 9;   /* unsigned int arithmetic wraps at 2^32 */
            print("%u %d %d %u %d\n", n, d, (int)sizeof(size_t), u, (int)(SIZE_MAX == 4294967295u));
            return 0;
        }"#,
    );
    assert_eq!(out, "400 -87 4 4294967295 1\n");
}

#[test]
fn pointers_to_pointers_and_strings() {
    let out = output(
        r#"
        static char *find(char *s, char c) { for (; *s; s++) if (*s == c) return s; return 0; }
        static void set(int **pp, int *v) { *pp = v; }
        const char *msg = "con" "cat" "enated";
        int main(void) {
            char text[] = "balanced ternary";
            char *p = find(text, 't');
            int v = 9, *q = 0;
            set(&q, &v);
            *q += 1;
            const char **m = &msg;
            print("%s|%d|%s|%c|%d\n", p, v, *m, (*m)[3], p == 0);
            return 0;
        }"#,
    );
    assert_eq!(out, "ternary|10|concatenated|c|0\n");
}

#[test]
fn control_flow_corners() {
    let out = output(
        r#"
        static int calls;
        static int touch(int v) { calls++; return v; }
        int main(void) {
            int n = 0;
            for (int i = 0; i < 10; i++) {
                switch (i % 3) {
                case 0: continue;
                case 1: n += 10; break;
                default: n += 1;
                }
                if (i == 8) break;
            }
            int a = touch(0) && touch(1);
            int b = touch(1) || touch(1);
            int c = touch(0) || (touch(2) && touch(3));
            unsigned char k = 250;
            int laps = 0;
            while (k != 4) { k++; laps++; }
            print("%d %d %d %d %d %d\n", n, a, b, c, calls, laps);
            return 0;
        }"#,
    );
    assert_eq!(out, "33 0 1 1 5 10\n");
}

#[test]
fn big_copies_and_initializers() {
    let out = output(
        r#"
        struct Big { char name[16]; long v[4]; };
        int arr[6] = {10, 20, 30, 40, 50, 60};
        int *third = &arr[2];
        const char *tail = "abcdef" + 3;
        struct Pair { const char *k; int *v; } pairs[] = {{"a", &arr[0]}, {"b", &arr[5]}};
        static struct Big pick(int which, struct Big x, struct Big y) { return which ? x : y; }
        int main(void) {
            int zeros[40] = {0};
            struct Big x = {"first", {1, 2, 3, 4}}, y = {"second", {5, 6, 7, 8}};
            struct Big z = pick(0, x, y);
            int s = 0;
            for (int i = 0; i < 40; i++) s += zeros[i];
            int *p = &arr[5];
            print("%d %d %s %s %ld %d %s %d %d %ld\n", *third, third[-1], tail, z.name, z.v[3], s,
                  pairs[1].k, *pairs[1].v, (int)(p - third), (long)sizeof(struct Big));
            return 0;
        }"#,
    );
    assert_eq!(out, "30 20 def second 8 0 b 60 3 48\n");
}

#[test]
fn ternary_memory() {
    let out = output(
        r#"
        struct T { char c; __tword w; __tryte t[2]; };
        __tword gw = 0t1T1T1T1T;
        __tryte trytes[3] = {-9841, 0, 9841};
        struct T gt = {'z', -100, {3, -3}};
        static __tword sum(int n, ...) {
            va_list ap; va_start(ap, n);
            __tword s = 0;
            for (int i = 0; i < n; i++) s += va_arg(ap, __tword);
            va_end(ap);
            return s;
        }
        int main(void) {
            struct T local = gt;
            local.w += gw;
            __tword arr[4];
            for (int i = 0; i < 4; i++) arr[i] = (__tword)i * 0t1T;
            print("%t %d %d %t %t %d\n", gw, (int)trytes[0], (int)(trytes[2] + trytes[0]), local.w,
                  arr[3], (int)local.t[1]);
            print("%t %d %d\n", sum(8, (__tword)1, (__tword)2, (__tword)3, (__tword)4, (__tword)5,
                  (__tword)6, (__tword)7, (__tword)8), (int)_Alignof(struct T), (int)sizeof(struct T));
            return 0;
        }"#,
    );
    // gw = 0t1T1T1T1T = 5 + 9·5·... computed below; struct T: c at 0, w at 3, t at 6, size 8 → 9.
    let gw: i64 = [1, -1, 1, -1, 1, -1, 1, -1]
        .iter()
        .fold(0, |v, t| v * 3 + t);
    let tern = |mut v: i64| {
        let mut s = String::new();
        loop {
            let r = v.rem_euclid(3);
            let (d, c) = if r == 2 {
                (-1, 'T')
            } else {
                (r, if r == 1 { '1' } else { '0' })
            };
            s.insert(0, c);
            v = (v - d) / 3;
            if v == 0 {
                break s;
            }
        }
    };
    assert_eq!(
        out,
        format!(
            "{} -9841 0 {} {} -3\n{} 3 9\n",
            tern(gw),
            tern(gw - 100),
            tern(3 * 2),
            tern(36)
        )
    );
}

#[test]
fn unsigned_long_comparisons_and_variable_shifts() {
    let out = output(
        r#"
        int main(void) {
            unsigned long big = 0x8000000000000000UL, small = 1;
            long neg = -1;
            unsigned x = 0xF0F0F0F0u;
            int k = 28;
            print("%d %d %d %d\n", big > small, (unsigned long)neg > big, neg < (long)small, big == (big | 0));
            print("%u %u %d %d\n", x << 4, x >> k, 1 << k, -64 >> 3);
            return 0;
        }"#,
    );
    assert_eq!(out, "1 1 1 1\n252645120 15 268435456 -8\n");
}

/// Every access through a pointer reaches memory, in order: what `volatile`
/// asks for, so that a kernel can poll a device register (ADR-0027).
#[test]
fn accesses_through_pointers_are_kept() {
    let asm = |src: &str| {
        tricc::compile("t.c", src, &Options::default(), tricc::Stage::Asm)
            .unwrap_or_else(|e| panic!("{e}"))
            .text
    };
    let count = |text: &str, op: &str| {
        text.lines()
            .filter(|l| l.split_whitespace().next() == Some(op))
            .count()
    };
    // An unused read, then two writes of which the first is overwritten.
    let text = asm("void f(volatile __tword *r) { (void)*r; *r = 1; *r = 2; }");
    assert_eq!(count(&text, "LW"), 1, "{text}");
    assert_eq!(count(&text, "SW"), 2, "{text}");
    // A polling loop reads the register on every turn.
    assert_eq!(
        status(
            "volatile __tword cell = 3;\n\
             __tword wait(volatile __tword *r) { __tword n = 0; while (*r != 0) { n++; *r = *r - 1; } return n; }\n\
             int main(void) { return (int)wait(&cell); }"
        ),
        3
    );
}

/// A pointer converts to and from `__tword` by a cast, keeping its address
/// (spec §11.7); not to a narrower ternary type.
#[test]
fn pointers_cast_to_and_from_words() {
    assert_eq!(
        status(
            "int cell = 42;\n\
             int main(void) { __tword a = (__tword)&cell; int *p = (int *)(a + 0); return *p + (int)(a % 3); }"
        ),
        42
    );
    let err = tricc::compile(
        "t.c",
        "int x; __tryte f(void) { return (__tryte)&x; }",
        &Options::default(),
        tricc::Stage::Asm,
    )
    .unwrap_err();
    assert!(err.to_string().contains("cannot cast"), "{err}");
}

/// Each function and each item of data gets a section of its own, so that
/// a linker can leave out the ones a program does not use (ADR-0040).
#[test]
fn each_function_and_item_of_data_has_its_own_section() {
    let src = "static int count;\nint table[2] = {1, 2};\n\
               static int helper(void) { return count; }\n\
               const char *name(void) { return \"hi\"; }\n\
               int main(void) { return helper(); }\n";
    let asm = tricc::compile("t.c", src, &Options::default(), tricc::Stage::Asm)
        .unwrap()
        .text;
    for section in [
        ".text.helper",
        ".text.name",
        ".text.main",
        ".rodata.__str0",
        ".data.table",
        ".bss.count",
    ] {
        assert!(
            asm.contains(&format!(".section {section}\n")),
            "{section} in\n{asm}"
        );
    }
    let object = tricc::assemble("t.s", &asm).unwrap();
    let call = object
        .relocs
        .iter()
        .find(|r| r.section.to_string() == ".text.main")
        .expect("main calls helper through a relocation");
    // helper is static: the relocation names its section.
    assert_eq!(call.target.to_string(), ".text.helper");
}

/// The assembly of `src`.
fn asm(src: &str) -> String {
    tricc::compile("t.c", src, &Options::default(), tricc::Stage::Asm)
        .unwrap()
        .text
}

/// `__builtin_thread_pointer()` is `tp`, and costs one instruction (spec §11.7).
#[test]
fn the_thread_pointer() {
    let s = asm("void *self(void) { return __builtin_thread_pointer(); }");
    assert!(
        s.contains("MV a0, tp") || s.contains("ADDI a0, tp, 0"),
        "{s}"
    );
    assert_eq!(
        output(
            "int main(void) { return __builtin_thread_pointer() != __builtin_thread_pointer(); }"
        ),
        ""
    );
}

#[test]
fn values_travel_in_the_registers_that_pass_them() {
    let s = asm("int g(int a, int b);\nint f(int a, int b) { return g(a, b); }\n");
    assert!(!s.contains("MV"), "{s}");
    // An address that a cast hides is still known.
    let s = asm("void g(void);\nint f(int a) { return ((int (*)(int))g)(a); }\n");
    assert!(s.contains("CALL g"), "{s}");
    // A stack object is reached from `sp`.
    let s = asm("void g(int *);\nint f(void) { int a[4]; g(a); return a[2]; }\n");
    assert!(s.contains("LO32S a0, ") && s.contains("(sp)"), "{s}");
}

#[test]
fn arguments_and_results_do_not_overwrite_each_other() {
    let src = r"
long pair(long a, long b) { return a * 3 + b; }
int six(int a, int b, int c, int d, int e, int f) { return a + 10 * b + 100 * c + 1000 * d + 10000 * e + 100000 * f; }
int turn(int a, int b, int c, int d, int e, int f) { return six(f, a, b, c, d, e); }
int swap(int a, int b, int c, int d, int e, int f) { return six(b, a, d, c, f, e); }
int same(int a, int b) { return six(a, a, b, b, a, b); }
long halves(long a, long b) { return pair(b, a); }
int high(long a) { long r = pair(a, a); return (int)(r >> 32); }
int main(void) {
    if (turn(1, 2, 3, 4, 5, 6) != 543216) return 1;
    if (swap(1, 2, 3, 4, 5, 6) != 563412) return 2;
    if (same(1, 2) != 212211) return 3;
    if (halves(5000000000L, 7) != 5000000021L) return 4;
    if (high(1L << 33) != 8) return 5;
    return 0;
}
";
    assert_eq!(status(src), 0);
}

#[test]
fn unions_and_anonymous_members() {
    let body = r#"
    union u { int i; char c[4]; struct { unsigned char lo, hi; } b; };
    static union u g = { .c = { 1, 2, 3, 4 } };
    struct shape { int kind; union { long l; struct { int x, y; }; }; int z; };
    static const struct shape s = { .kind = 1, .x = 5, .y = 6, .z = 3 };
    static union u next(union u v) { v.b.lo++; return v; }
    int main(void) {
        print("%d %d %d %d\n", g.i, g.b.hi, (int)sizeof(union u), (int)sizeof(struct shape));
        print("%d %d %d %ld %d\n", s.kind, s.x, s.z, s.l, (int)offsetof(struct shape, y));
        // Only one octet of w has a value when it is passed and returned.
        union u w;
        w.c[0] = 7;
        w = next(w);
        print("%d\n", w.c[0]);
        return 0;
    }"#;
    assert_eq!(
        output(&format!("#include <stddef.h>\n{body}")),
        "67305985 2 4 24\n1 5 3 25769803781 12\n8\n"
    );
}

/// The values are those of GCC and Clang for x86-64, whose layout this is.
#[test]
fn bit_fields() {
    let body = r#"
    struct f { int a:3; unsigned b:5; int :0; long c:40; _Bool d:1; char e; unsigned f:32; };
    static struct f g = { -2, 17, .c = -123456789012, 1, 'e', 4000000000u };
    static void octets(const void *p, int n) {
        const unsigned char *c = p;
        while (n--) print("%d ", *c++);
        print("\n");
    }
    int main(void) {
        print("%d %u %ld %d %c %u\n", g.a, g.b, (long)g.c, g.d, g.e, g.f);
        octets(&g, sizeof g);
        struct f v;
        v.a = 5; v.b = 40; v.c = -1; v.c--; v.d = 2;
        print("%d %u %ld %d\n", v.a, v.b, (long)v.c, v.d);
        print("%d %u %u %u\n", v.a = 9, ++v.b, v.b++, v.b);
        v.b -= 11;
        print("%u %d\n", v.b, v.b - 32 < 0);
        return (int)sizeof(struct f);
    }"#;
    let (status, out) = run(&format!("{PRINT}\n{body}"));
    assert_eq!(
        (status, out.as_str()),
        (
            24,
            "-2 17 -123456789012 1 e 4000000000\n\
             142 0 0 0 0 0 0 0 236 229 102 65 227 1 101 0 0 40 107 238 0 0 0 0 \n\
             -3 8 -2 1\n1 9 9 10\n31 1\n"
        )
    );
}

#[test]
fn designated_initializers() {
    let body = r#"
    static int a[] = { [3] = 7, 8, [1] = 2, [3] = 9 };
    static struct { int a[3]; struct { char s[4]; int t; } b[2]; } deep =
        { 1, 2, 3, "abc", 5, { "de", 6 } };
    struct p { int x, y; };
    union u { struct p p; char c[8]; };
    struct flex { int n; char d[]; };
    int main(void) {
        for (int i = 0; i < (int)(sizeof a / sizeof *a); i++) print("%d ", a[i]);
        print("\n%d %s %d %s %d\n", deep.a[2], deep.b[0].s, deep.b[0].t, deep.b[1].s, deep.b[1].t);
        struct p b[3] = { [1] = { 5, 6 }, { .y = 1 } }, c[2] = { [0].y = 3, 4, [0].x = 1 };
        print("%d %d %d %d\n", b[0].x, b[1].y, b[2].x, b[2].y);
        print("%d %d %d %d\n", c[0].x, c[0].y, c[1].x, c[1].y);
        // The last value counts, and the other member of a union goes away.
        union u v = { .p.x = 1, .p.y = 2, .c[1] = 1 };
        print("%d %d %d\n", v.p.x, v.p.y, (int)sizeof(struct flex));
        return 0;
    }"#;
    assert_eq!(
        output(body),
        "0 2 0 9 8 \n3 abc 5 de 6\n0 6 0 1\n1 3 4 0\n256 0 4\n"
    );
}

#[test]
fn compound_literals() {
    let body = r#"
    struct p { int x, y; };
    static int *table = (int []){ 4, 5, 6 };
    static struct p at = (struct p){ 8, 9 };
    static int sum(const struct p *p) { return p->x + p->y; }
    static struct p swap(struct p p) { return (struct p){ p.y, p.x }; }
    int main(void) {
        print("%d %d %d\n", table[2], at.y, sum(&(struct p){ .y = 4, .x = 3 }));
        print("%d %d\n", (struct p){ 1, 2 }.y, (int)sizeof (int []){ 1, 2, 3 });
        int s = 0;
        for (int i = 0; i < 4; i++) {
            int *r = &(int){ i };
            (*r)++;
            s += *r;
        }
        struct p q = swap((struct p){ s, 1 });
        q = (struct p){ q.y, .y = q.x };
        print("%d %d %s\n", q.x, q.y, (char []){ "word" });
        return 0;
    }"#;
    assert_eq!(output(body), "6 9 7\n2 12\n10 1 word\n");
}

#[test]
fn wide_strings() {
    let body = r#"
    #define NAME "ç"
    #define TEXT(s) #s
    static const wchar_t *const words[] = { L"um", L"três" };
    static wchar_t exact[2] = L"é€";
    int main(void) {
        wchar_t s[] = L"a" NAME L"\u20ac";
        print("%d %d %d %d %d\n", (int)(sizeof s / sizeof s[0]), s[0], s[1], s[2], s[3]);
        print("%d %d %c %d\n", exact[0], exact[1], words[1][0], words[1][2]);
        print("%d %d %d\n", L'\x1f600', L"abc"[3], (int)sizeof u8"ç");
        print("%s\n", TEXT(L"\u00e7" L'a'));
        return 0;
    }"#;
    assert_eq!(
        output(&format!("#include <stddef.h>\n{body}")),
        "4 97 231 8364 0\n233 8364 t 234\n128512 0 3\nL\"\\u00e7\" L'a'\n"
    );
}

/// The first message that the compiler has about `src`.
fn complaint(src: &str) -> String {
    match build(&[Input::C("t.c".into(), src.into())], &Options::default()) {
        Ok((_, warnings)) => warnings
            .first()
            .map(ToString::to_string)
            .unwrap_or_default(),
        Err(e) => e[0].clone(),
    }
}

#[test]
fn const_is_checked() {
    for change in [
        "void f(const int *p) { *p = 1; }",
        "void f(void) { const int k = 1; k++; }",
        "void f(void) { char *const p = 0; p = 0; }",
        "void f(const struct { char s[3]; } *p) { p->s[0] = 1; }",
        "struct s { const int a; }; void f(struct s *a, struct s *b) { *a = *b; }",
        "typedef const int c; c n[2]; void f(void) { n[1] = 2; }",
        "const char *const n[] = { \"a\" }; void f(void) { n[0] = 0; }",
    ] {
        let said = complaint(&format!("{change} int main(void) {{ return 0; }}"));
        assert!(
            said.contains("a const object cannot be changed"),
            "{change}: {said}"
        );
    }
    for lost in [
        "char *f(const char *s) { return s; }",
        "const int n[3]; int *f(void) { return n; }",
        "const int k = 1; int *f(void) { return &k; }",
        "void g(int *p) { *p = 0; } void f(const int *p) { g(p); }",
    ] {
        let said = complaint(&format!("{lost} int main(void) {{ return 0; }}"));
        assert!(said.contains("loses const"), "{lost}: {said}");
    }
    for fine in [
        "const char *f(char *s) { return s; }",
        "void f(const char *s) { s++; } const char *t; void h(void) { t = \"x\"; }",
        "int f(const int x); int f(int x) { return x; }",
        "char *f(const char *s) { return (char *)s; }",
    ] {
        assert_eq!(
            complaint(&format!("{fine} int main(void) {{ return 0; }}")),
            "",
            "{fine}"
        );
    }
}

#[test]
fn what_structures_and_initializers_cannot_be() {
    for (src, message) in [
        (
            "struct s { int a:3; }; int *f(struct s *p) { return &p->a; }",
            "bit-field",
        ),
        ("struct s { int a:33; };", "a bit-field of 33 bits"),
        ("struct s { __tword a:3; };", "binary integer type"),
        (
            "struct s { int a; struct { int a; }; };",
            "duplicate member a",
        ),
        (
            "union u { int a; }; struct u x;",
            "u is not the tag of a struct",
        ),
        ("int a[2] = { 1, 2, 3 };", "too many initializers"),
        ("int a[2] = { [2] = 1 };", "index 2 is outside"),
        ("struct s { int a; } x = { .b = 1 };", "has no member b"),
        (
            "struct s { int n; char d[]; } x = { 1, \"a\" };",
            "too many initializers",
        ),
        (
            "int f(void) { static int *p = (int []){ 1 }; return *p; }",
            "must be a constant",
        ),
    ] {
        let said = complaint(&format!("{src} int main(void) {{ return 0; }}"));
        assert!(said.contains(message), "{src}: {said}");
    }
}

/// The scope of a name begins before its initializer (C11 §6.2.1p7).
#[test]
fn a_name_in_its_own_initializer() {
    let src = "
struct list { struct list *next; int n; int more[3]; };
static struct list ring = { &ring, 1 };
long outer = sizeof outer;
int x = 5;
int main(void) {
    static struct list self = { &self, 2 };
    struct list a = { &a, sizeof a, { sizeof a.more } };
    void *p = &p;
    int c = sizeof c;
    {
        long x = sizeof x;          /* and not of the x outside */
        if (x != 8) return 1;
        int y = y;                  /* has no value, but may be written */
        y = 3;
        if (y != 3) return 2;
    }
    int list[] = { x, x + 1 };
    if (ring.next->next->n != 1 || outer != 8 || self.next != &self || self.next->n != 2) return 3;
    if (a.next != &a || a.next->n != sizeof a || a.more[0] != 12) return 4;
    if (p != (void *)&p || c != 4 || list[1] != 6) return 5;
    return 0;
}";
    assert_eq!(status(src), 0);
}

/// Every instruction knows its source line, and knowing it changes no code.
#[test]
fn source_lines() {
    const SOURCE: &str = "\
int seen;
int twice(int x)
{
    int y = x * 2;
    seen = y;
    return y;
}
int main(void)
{
    int total = 0;
    for (int i = 0;
         i < 4;
         i++) {
        total +=
            twice(i);
    }
#line 100 \"other.c\"
    while (total > 3)
        total -= 5;
    return total + seen;
}
";
    let compile = |debug| {
        let options = Options {
            debug,
            ..Options::default()
        };
        tricc::compile("t.c", SOURCE, &options, tricc::Stage::Asm)
            .unwrap()
            .text
    };
    let (with, without) = (compile(true), compile(false));
    let stripped: String = with
        .lines()
        .filter(|l| !l.trim_start().starts_with(".loc"))
        .flat_map(|l| [l, "\n"])
        .collect();
    assert_eq!(stripped, without);

    let object = tricc::assemble_debug("t.c", &with).unwrap();
    assert_eq!(object.files, ["t.c", "other.c"]);
    let lines = |section: &str| -> Vec<(usize, u32)> {
        let of_it = object
            .lines
            .iter()
            .filter(|l| l.section.to_string() == section);
        of_it.map(|l| (l.file, l.line)).collect()
    };
    assert_eq!(lines(".text.twice"), [(0, 4), (0, 5), (0, 6)]);
    let main = lines(".text.main");
    for line in [
        (0, 8),
        (0, 12),
        (0, 13),
        (0, 14),
        (0, 15),
        (1, 100),
        (1, 101),
        (1, 102),
    ] {
        assert!(main.contains(&line), "{line:?} in {main:?}");
    }
}
