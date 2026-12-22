#!/usr/bin/env python3
"""Checks what ADR-0102 says of its balanced-ternary formats for real numbers.

Run from anywhere:   python3 scripts/ternary_float.py

A format has K trits of exponent above F trits of fraction. Its claims are checked
for every word, and every pair of words, of small formats, and on random operands of
the two formats that the ADR proposes. The arithmetic is exact, with fractions.
Only the Python standard library is used.
"""

from __future__ import annotations

import math
import random
from fractions import Fraction as Q

NAN = "nan"
INF = math.inf


class Format:
    """K trits of exponent over F trits of fraction (ADR-0102)."""

    def __init__(self, k: int, f: int):
        self.k, self.f = k, f
        self.unit = 3**f
        self.half = (self.unit - 1) // 2
        self.top = (3**k - 1) // 2          # the exponent field of infinity and NaN
        self.bias = (3**k + 1) // 4         # that of 1
        self.max_word = (3 ** (k + f) - 1) // 2
        self.infinity = self.top * self.unit - self.half
        self.largest = self.infinity - 1

    def value(self, w: int):
        if w < 0:
            v = self.value(-w)
            return v if v is NAN else -v
        if w >= self.infinity:
            return INF if w == self.infinity else NAN
        field = (w + self.half) // self.unit
        g = w - field * self.unit
        e = max(field, 1) - self.bias
        m = g if field == 0 else self.unit + g
        return Q(m) * Q(3) ** (e - self.f)

    def encode(self, v: Q) -> int:
        """v cut after F + 1 trits, or at the least place that the format has. A v
        halfway between two values, which has no last trit, goes toward 0."""
        if v < 0:
            return -self.encode(-v)
        if v == 0:
            return 0
        n, d = v.numerator, v.denominator
        e = math.floor((math.log2(n) - math.log2(d)) / math.log2(3))
        while Q(3) ** e * 3 <= 2 * v:       # so that v / 3^e is in (1/2, 3/2)
            e += 1
        while Q(3) ** e > 2 * v:
            e -= 1
        if 2 * v == Q(3) ** e:              # 1/2 is the end of what is below
            e -= 1
        e = max(e, 1 - self.bias)
        m = self.round(v / Q(3) ** (e - self.f))
        w = m + (e + self.bias - 1) * self.unit
        return min(w, self.infinity)

    @staticmethod
    def round(q: Q) -> int:
        n = math.floor(q)
        return n + (q - n > Q(1, 2))        # q > 0: a tie goes toward 0


def is_tie(fmt: Format, v: Q) -> bool:
    w = abs(fmt.encode(v))
    if w >= fmt.largest or fmt.value(w) == abs(v):
        return False
    return abs(v) * 2 == fmt.value(w) + fmt.value(w + 1)


def small(k: int, f: int) -> None:
    fmt = Format(k, f)
    words = range(-fmt.infinity + 1, fmt.infinity)
    values = [fmt.value(w) for w in words]
    assert all(a < b for a, b in zip(values, values[1:])), "order"
    assert all(fmt.value(-w) == -fmt.value(w) for w in words), "negation"
    assert all(fmt.encode(v) == w for w, v in zip(words, values)), "round trip"
    ties = {"+": 0, "*": 0, "/": 0}
    cuts = far = 0
    for a in values:
        for b in values:
            ties["+"] += is_tie(fmt, a + b)
            ties["*"] += is_tie(fmt, a * b)
            if b:
                ties["/"] += is_tie(fmt, a / b)
            # Half a unit in the last place of the result at most, and the nearest,
            # but for a v just above the gap below a new exponent.
            for v in (a + b, a * b) + ((a / b,) if b else ()):
                w = fmt.encode(v)
                if abs(w) < fmt.largest:
                    x, d = abs(w), abs(fmt.value(w) - v)
                    field = max((x + fmt.half) // fmt.unit, 1)
                    assert 2 * d <= Q(3) ** (field - fmt.bias - f), "half a unit"
                    cuts += 1
                    if d > min(abs(fmt.value(w - 1) - v), abs(fmt.value(w + 1) - v)):
                        far += 1
                        g = x - field * fmt.unit
                        assert g == -fmt.half and field > 1, "nearest"
    assert ties["+"] == ties["*"] == 0
    # The error of a sum is itself a value, if nothing overflows.
    for a in values:
        for b in values:
            w = fmt.encode(a + b)
            if abs(w) < fmt.infinity:
                e = a + b - fmt.value(w)
                assert fmt.value(fmt.encode(e)) == e, "error of a sum"
    # Rounding twice is rounding once: from two trits more to this one.
    wide = Format(k, f + 2)
    for a in values:
        for b in values:
            for v in (a + b, a * b) + ((a / b,) if b else ()):
                w = wide.encode(v)
                if abs(w) < wide.infinity:
                    assert fmt.encode(wide.value(w)) == fmt.encode(v), "twice"
    print(f"{k} + {f} trits: {len(values)} values, all pairs right; ties: {ties}; not the nearest: {far} of {cuts}")


def large(name: str, k: int, f: int) -> None:
    fmt = Format(k, f)
    p = f + 1
    rng = random.Random(1)
    n = 20000
    ties = 0
    for _ in range(n):
        a = rng.randint(-fmt.largest, fmt.largest)
        b = a + rng.randint(-20 * fmt.unit, 20 * fmt.unit) if rng.random() < 0.7 else rng.randint(-fmt.largest, fmt.largest)
        b = max(-fmt.largest, min(fmt.largest, b))
        x, y = fmt.value(a), fmt.value(b)
        assert (x < y) == (a < b) and fmt.value(-a) == -x
        assert fmt.encode(x) == a
        assert not is_tie(fmt, x + y)
        ties += y != 0 and is_tie(fmt, x / y)
    log = math.log10(3)
    print(f"{name}: {p} trits, {p * math.log2(3):.1f} bits, relative error <= {float(Q(1, fmt.unit)):.3g}")
    print(f"  1 is {fmt.encode(Q(1))}, exponent field {fmt.bias}, from {1 - fmt.bias} to {fmt.top - 1 - fmt.bias}")
    lg = lambda v: (math.log10(v.numerator) - math.log10(v.denominator))
    print(f"  largest 10^{lg(fmt.value(fmt.largest)):.2f}, least normal 10^{lg(fmt.value(fmt.unit - fmt.half)):.2f}, least 10^{lg(fmt.value(1)):.2f}")
    print(f"  integers exact to {(3**p - 1) // 2}; decimal digits kept {math.floor(f * log)}, needed {math.ceil(p * log) + 1}")
    print(f"  {n} random pairs right; ties in division: {ties}")


def sums() -> None:
    """The demo of M32: 0.1, ten thousand times, and 1/3 three times."""
    t, d = Format(6, 21), Format(9, 45)
    import struct

    f32 = lambda x: struct.unpack("f", struct.pack("f", x))[0]
    for name, fmt in (("27 trits", t), ("54 trits", d)):
        tenth, total = fmt.value(fmt.encode(Q(1, 10))), Q(0)
        for _ in range(10000):
            total = fmt.value(fmt.encode(total + tenth))
        print(f"0.1 x 10000, {name}: off by {float(total - 1000):.3g}")
    a = b = 0.0
    for _ in range(10000):
        a, b = f32(a + f32(0.1)), b + 0.1
    print(f"0.1 x 10000, binary32: off by {a - 1000:.3g}; binary64: {float(Q(b) - 1000):.3g}")


if __name__ == "__main__":
    for k, f in ((2, 1), (2, 2), (2, 3), (3, 1), (3, 2)):
        small(k, f)
    large("27 trits", 6, 21)
    large("54 trits", 9, 45)
    for k in (5, 6, 7):
        fm = Format(k, 27 - k)
        print(f"27 trits with {k} of exponent: precision {28 - k}, {(28-k)*math.log2(3):.1f} bits, largest 10^{(fm.top - 1 - fm.bias) * math.log10(3) + math.log10(1.5):.1f}")
    for k in (7, 8, 9):
        fm = Format(k, 54 - k)
        print(f"54 trits with {k} of exponent: precision {55 - k}, {(55-k)*math.log2(3):.1f} bits, largest 10^{(fm.top - 1 - fm.bias) * math.log10(3) + math.log10(1.5):.1f}")
    sums()
