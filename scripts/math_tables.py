#!/usr/bin/env python3
"""Write os/user/lib/math_tables.h: the constants of the C library's
<math.h> (ADR-0095).

    python3 scripts/math_tables.py > os/user/lib/math_tables.h

It needs mpmath, which nothing else in the repository does: the header is
kept with the sources, so only a change to a table needs this script.
Every constant is computed with 200 bits and then rounded. A polynomial is
the one of its degree through the Chebyshev points of its interval; the
comment above it says how far it is from the function there.
"""

from mpmath import mp, mpf

mp.prec = 200


def lit(x):
    """x as a double, exactly."""
    return float(x).hex()


def table(name, values, per_line=3):
    print(f"static const double {name}[{len(values)}] = {{")
    text = [lit(v) for v in values]
    for i in range(0, len(text), per_line):
        print("    " + ", ".join(text[i : i + per_line]) + ",")
    print("};\n")


def pair(name, x):
    """x as the sum of two doubles."""
    hi = mpf(float(x))
    print(f"#define {name}_HI {lit(hi)}")
    print(f"#define {name}_LO {lit(x - hi)}\n")


def cut(x, bits):
    """x as a multiple of 2^-bits."""
    return mp.nint(x * mpf(2) ** bits) / mpf(2) ** bits


def polynomial(name, what, f, a, b, terms, error):
    """Coefficients of 1, z, z^2 ... for f on [a, b]."""
    a, b = mpf(a), mpf(b)
    fit = mp.chebyfit(f, [a, b], terms)
    rounded = [mpf(float(c)) for c in fit]
    worst = max(
        abs(error(z, mp.polyval(rounded, z) - f(z)))
        for z in (a + (b - a) * mpf(i) / 997 for i in range(1, 997))
    )
    print(f"/* {what}: 2^{float(mp.log(worst, 2)):.1f} of the result. */")
    table(name, rounded[::-1])


def series(f, terms):
    return lambda z: sum(f(k) * z**k for k in range(terms))


print("""/* math_tables.h: written by scripts/math_tables.py; do not edit. */

/* A name with _HI and _LO is a number as the sum of two doubles. */""")
pair("PI", mp.pi)
pair("HALF_PI", mp.pi / 2)
pair("LN2", mp.log(2))
pair("INV_LN2", 1 / mp.log(2))
pair("INV_LN10", 1 / mp.log(10))
pair("LOG10_2", mp.log10(2))
pair("HALF_LOG_2PI", mp.log(2 * mp.pi) / 2)

print("/* The bits of 2/pi, after the point. */")
bits = int(mp.floor(0))
mp.prec = 1400
bits = int(mp.floor(2 / mp.pi * mpf(2) ** 1280))
mp.prec = 200
words = [bits >> (32 * (39 - i)) & 0xFFFFFFFF for i in range(40)]
print("static const unsigned two_over_pi[40] = {")
for i in range(0, 40, 6):
    print("    " + ", ".join(f"0x{w:08x}" for w in words[i : i + 6]) + ",")
print("};\n")

N = 64
step = mp.log(2) / N
first = cut(step, 41)
print("/* exp: e^x = 2^(n / 64) e^r. EXP_STEP is ln 2 / 64 in so few bits that n\n   times it is exact, and EXP_STEP_LO what is missing. */")
print(f"#define EXP_PER_LN2 {lit(N / mp.log(2))}")
print(f"#define EXP_STEP {lit(first)}")
print(f"#define EXP_STEP_LO {lit(step - first)}\n")
powers = [mpf(2) ** (mpf(i) / N) for i in range(N)]
print("/* 2^(i / 64), as pairs. */")
table("exp_table", [v for p in powers for v in (float(p), p - mpf(float(p)))], 4)
print("/* (e^r - 1 - r) / r^2. */")
table("exp_poly", [1 / mp.factorial(k + 2) for k in range(6)])

M = 128
print("/* log: x = 2^k z with z from 45/64 to 45/32, in 128 parts of the bits of z.\n   For each: 1/c in 10 bits, and log c in so few bits that adding k ln 2 is\n   exact, and what is missing. */")
ln2_first = cut(mp.log(2), 42)
print(f"#define LOG_LN2 {lit(ln2_first)}")
print(f"#define LOG_LN2_LO {lit(mp.log(2) - ln2_first)}")
start = 0x3FE6800000000000
print(f"#define LOG_START 0x{start:x}ul")
import struct


def of_bits(u):
    return struct.unpack("<d", struct.pack("<Q", u))[0]


rows, widest = [], 0
for i in range(M):
    a = mpf(of_bits(start + (i << 45)))
    b = mpf(of_bits(start + ((i + 1) << 45) - 1))
    inv = mpf(1) if a == 1 or (b < 1 and 1 - b < mpf(2) ** -50) else cut(2 / (a + b), 9)
    widest = max(widest, abs(a * inv - 1), abs(b * inv - 1))
    c = -mp.log(inv)
    rows += [inv, cut(c, 42), c - cut(c, 42)]
print(f"/* |z / c - 1| is at most {float(widest):.5f}. */")
table("log_table", rows, 3)
print("/* (log(1 + r) - r + r^2 / 2) / r^3. */")
table("log_poly", [mpf((-1) ** k) / (k + 3) for k in range(8)])

quarter = (mp.pi / 4 * mpf("1.0001")) ** 2
polynomial(
    "sin_poly", "(sin x / x - 1) / x^2, of x^2",
    series(lambda k: mpf((-1) ** (k + 1)) / mp.factorial(2 * k + 3), 20),
    0, quarter, 6, lambda z, e: e * z,
)
polynomial(
    "cos_poly", "(cos x - 1 + x^2 / 2) / x^4, of x^2",
    series(lambda k: mpf((-1) ** k) / mp.factorial(2 * k + 4), 20),
    0, quarter, 6, lambda z, e: e * z * z,
)
print("/* atan(i / 16), as pairs. */")
arcs = [mp.atan(mpf(i) / 16) for i in range(17)]
table("atan_table", [v for p in arcs for v in (float(p), p - mpf(float(p)))], 4)
print("/* (atan t / t - 1) / t^2, of t^2. */")
table("atan_poly", [mpf((-1) ** (k + 1)) / (2 * k + 3) for k in range(6)])

polynomial(
    "erf_poly", "erf x / x - 1, of x^2, for x to 0.75",
    lambda z: mp.erf(mp.sqrt(z)) / mp.sqrt(z) - 1 if z > 0 else 2 / mp.sqrt(mp.pi) - 1,
    0, 0.5626, 12, lambda z, e: e,
)
print("/* erfc x = e^(-x^2) g / x, where g is a polynomial of 1 / x - m. */")
EDGES = [(0.75, 1.0), (1.0, 1.375), (1.375, 2.0), (2.0, 3.5), (3.5, 6.5), (6.5, 28.0)]
for i, (a, b) in enumerate(EDGES):
    m = cut((1 / mpf(a) + 1 / mpf(b)) / 2, 6)
    print(f"#define ERFC_MIDDLE_{i} {lit(m)}")

    def g(t, m=m):
        x = 1 / (t + m)
        return x * mp.erfc(x) * mp.exp(x * x)

    polynomial(
        f"erfc_poly_{i}", f"for x from {a} to {b}", g,
        1 / mpf(b) - m, 1 / mpf(a) - m, 15,
        lambda t, e, g=g: e / g(t),
    )

print("/* The series of Stirling: (log gamma(x) - (x - 1/2) log x + x\n   - log(2 pi) / 2) x, of 1 / x^2. */")
table("stirling", [mp.bernoulli(2 * k) / (2 * k * (2 * k - 1)) for k in range(1, 10)])
for name, a, b in (("low", 0.75, 1.5), ("high", 1.5, 2.5)):
    middle = mpf(1) if name == "low" else mpf(2)

    def h(t, middle=middle):
        x = middle + t
        if x == 1:
            return mp.euler
        if x == 2:
            return 1 - mp.euler
        return mp.loggamma(x).real / ((x - 1) * (x - 2))

    polynomial(
        f"lgamma_{name}", f"log gamma(x) / ((x - 1) (x - 2)), of x - {int(middle)}, x from {a} to {b}",
        h, a - middle, b - middle, 24 if name == "low" else 18,
        lambda t, e, h=h: e / h(t),
    )
