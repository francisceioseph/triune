/* float.c: floating point for tricc (ADR-0095), in software.
 *
 * The values are the binary32 and binary64 formats of IEEE 754, held as
 * integers: a `float` as an `unsigned`, a `double` as an `unsigned long`.
 * The compiler calls these functions for the operators of C. Every result
 * is the exact one rounded to the nearest value, and to the even one of two
 * that are as near. There are no other roundings, and no flags.
 *
 * Inside, a number is a sign, an exponent `e` as in the format, and 64 bits
 * `hi`, `lo` whose first one is worth 2^(e - 1023). A double has 53 of
 * them, so 11 are left for what rounding needs to know.
 */

/* The halves of a word taken as a 64-bit integer: a __tword has room for 41
   bits and a sign, so sums and small products of halves need no carry. */
#define LOW(w)  ((unsigned)(w))
#define HIGH(w) ((int)((long)(w) >> 32))
#define PAIR(hi, lo) ((unsigned long)(hi) << 32 | (lo))

#define SIGN 0x80000000u
#define NAN_BITS 0x7ff8000000000000ul

/* How many of the 32 bits before the first one are 0. */
static int zeros(unsigned v) {
    int n = 0;
    if (v < 0x10000u) { n += 16; v <<= 16; }
    if (v < 0x1000000u) { n += 8; v <<= 8; }
    if (v < 0x10000000u) { n += 4; v <<= 4; }
    if (v < 0x40000000u) { n += 2; v <<= 2; }
    return v < SIGN ? n + 1 : n;
}

/* The value rounded to a double. The first bit of `hi` is 1. */
static unsigned long pack(unsigned sign, int e, unsigned hi, unsigned lo) {
    if (e <= 0) {
        /* Below the normal numbers the first bit moves down. */
        int n = 1 - e;
        if (n > 63)
            return PAIR(sign, 0u);
        unsigned lost;
        if (n >= 32) {
            lost = n == 32 ? lo : lo | hi << (64 - n);
            lo = n == 32 ? hi : hi >> (n - 32);
            hi = 0;
        } else {
            lost = lo << (32 - n);
            lo = lo >> n | hi << (32 - n);
            hi >>= n;
        }
        if (lost)
            lo |= 1;
        e = 1;
    }
    unsigned rest = lo & 0x7ff;
    lo = lo >> 11 | hi << 21;
    /* The first bit adds 1 to the exponent, if it is there. */
    __tword high = ((__tword)(e - 1) * 0x100000) + (hi >> 11);
    if (rest > 0x400 || rest == 0x400 && (lo & 1)) {
        lo++;
        if (lo == 0)
            high = high + 1;
    }
    if (high >= 0x7ff00000)
        return PAIR(sign | 0x7ff00000u, 0u);
    return PAIR(sign | (unsigned)high, lo);
}

/* As pack, for any bits but 0. */
static unsigned long round_up(unsigned sign, int e, unsigned hi, unsigned lo) {
    if (hi == 0) {
        hi = lo;
        lo = 0;
        e -= 32;
    }
    int n = zeros(hi);
    if (n > 0) {
        hi = hi << n | lo >> (32 - n);
        lo <<= n;
    }
    return pack(sign, e - n, hi, lo);
}

/* What one operand that is infinite, or not a number, makes of a sum. */
static unsigned long odd_sum(unsigned long a, unsigned long b) {
    unsigned long x = a << 1, y = b << 1, inf = 0xffe0000000000000ul;
    if (x > inf || y > inf || x == inf && y == inf && a != b)
        return NAN_BITS;
    return x == inf ? a : b;
}

unsigned long __adddf3(unsigned long a, unsigned long b) {
    unsigned ahi = (unsigned)(a >> 32), alo = (unsigned)a;
    unsigned bhi = (unsigned)(b >> 32), blo = (unsigned)b;
    int ea = ahi >> 20 & 0x7ff, eb = bhi >> 20 & 0x7ff;
    if (ea == 0x7ff || eb == 0x7ff)
        return odd_sum(a, b);
    unsigned sign = ahi & SIGN;
    int differ = (ahi ^ bhi) >> 31;
    ahi &= ~SIGN;
    bhi &= ~SIGN;
    if (ahi < bhi || ahi == bhi && alo < blo) {
        /* The larger one first: it gives its sign. */
        unsigned t = ahi; ahi = bhi; bhi = t;
        t = alo; alo = blo; blo = t;
        int e = ea; ea = eb; eb = e;
        if (differ)
            sign ^= SIGN;
    }
    ahi &= 0xfffff;
    bhi &= 0xfffff;
    if (ea) ahi |= 0x100000; else ea = 1;
    if (eb) bhi |= 0x100000; else eb = 1;
    ahi = ahi << 11 | alo >> 21;
    alo <<= 11;
    bhi = bhi << 11 | blo >> 21;
    blo <<= 11;
    int d = ea - eb;
    if (d >= 32) {
        unsigned lost = blo;
        blo = bhi;
        bhi = 0;
        d -= 32;
        if (d >= 32) {
            lost |= blo;
            blo = 0;
        } else if (d) {
            lost |= blo << (32 - d);
            blo >>= d;
        }
        if (lost)
            blo |= 1;
    } else if (d) {
        unsigned lost = blo << (32 - d);
        blo = blo >> d | bhi << (32 - d);
        bhi >>= d;
        if (lost)
            blo |= 1;
    }
    __tword lo, hi;
    if (differ) {
        lo = (__tword)alo - blo;
        hi = (__tword)ahi - bhi + HIGH(lo);
        ahi = LOW(hi);
        alo = LOW(lo);
        if (ahi == 0 && alo == 0)
            return 0;
    } else {
        lo = (__tword)alo + blo;
        hi = (__tword)ahi + bhi + HIGH(lo);
        ahi = LOW(hi);
        alo = LOW(lo);
        if (HIGH(hi)) {
            alo = alo >> 1 | ahi << 31 | (alo & 1);
            ahi = ahi >> 1 | SIGN;
            ea++;
        }
    }
    if (ahi & SIGN)
        return pack(sign, ea, ahi, alo);
    if ((ahi | alo) == 0)
        return PAIR(sign, 0u);
    return round_up(sign, ea, ahi, alo);
}

unsigned long __subdf3(unsigned long a, unsigned long b) {
    return __adddf3(a, b ^ 0x8000000000000000ul);
}

/* The parts of a number that is not 0: its bits so that the first is 1. */
struct parts { unsigned hi, lo; int e; };

static void unpack(struct parts *p, unsigned hi, unsigned lo) {
    p->e = hi >> 20 & 0x7ff;
    hi &= 0xfffff;
    if (p->e == 0) {
        p->e = 1;
        p->hi = hi << 11 | lo >> 21;
        p->lo = lo << 11;
        if (p->hi == 0) {
            p->hi = p->lo;
            p->lo = 0;
            p->e -= 32;
        }
        int n = zeros(p->hi);
        if (n) {
            p->hi = p->hi << n | p->lo >> (32 - n);
            p->lo <<= n;
            p->e -= n;
        }
        return;
    }
    p->hi = (hi | 0x100000) << 11 | lo >> 21;
    p->lo = lo << 11;
}

unsigned long __muldf3(unsigned long a, unsigned long b) {
    unsigned sign = (unsigned)((a ^ b) >> 32) & SIGN;
    unsigned long x = a << 1, y = b << 1, inf = 0xffe0000000000000ul;
    if (x >= inf || y >= inf) {
        if (x > inf || y > inf || x == 0 || y == 0)
            return NAN_BITS;
        return PAIR(sign | 0x7ff00000u, 0u);
    }
    if (x == 0 || y == 0)
        return PAIR(sign, 0u);
    struct parts p, q;
    unpack(&p, (unsigned)(a >> 32), (unsigned)a);
    unpack(&q, (unsigned)(b >> 32), (unsigned)b);
    unsigned long low = (unsigned long)p.lo * q.lo;
    unsigned long m = (unsigned long)p.lo * q.hi, n = (unsigned long)p.hi * q.lo;
    unsigned long top = (unsigned long)p.hi * q.hi;
    __tword mid = (__tword)(unsigned)(low >> 32) + (unsigned)m + (unsigned)n;
    __tword lo = (__tword)(unsigned)top + (unsigned)(m >> 32) + (unsigned)(n >> 32) + HIGH(mid);
    unsigned hi = (unsigned)(top >> 32) + HIGH(lo), l = LOW(lo);
    unsigned rest = LOW(mid);
    int e = p.e + q.e - 1022;
    if (!(hi & SIGN)) {
        hi = hi << 1 | l >> 31;
        l = l << 1 | rest >> 31;
        rest <<= 1;
        e--;
    }
    if (rest | (unsigned)low)
        l |= 1;
    return pack(sign, e, hi, l);
}

unsigned long __divdf3(unsigned long a, unsigned long b) {
    unsigned sign = (unsigned)((a ^ b) >> 32) & SIGN;
    unsigned long x = a << 1, y = b << 1, inf = 0xffe0000000000000ul;
    if (x > inf || y > inf || x == inf && y == inf || x == 0 && y == 0)
        return NAN_BITS;
    if (x == inf || y == 0)
        return PAIR(sign | 0x7ff00000u, 0u);
    if (x == 0 || y == inf)
        return PAIR(sign, 0u);
    struct parts p, q;
    unpack(&p, (unsigned)(a >> 32), (unsigned)a);
    unpack(&q, (unsigned)(b >> 32), (unsigned)b);
    int e = p.e - q.e + 1022;
    unsigned dhi = q.hi, dlo = q.lo;
    __tword hi = p.hi, lo = p.lo;
    /* The quotient is to be less than 1, and at least 1/2. */
    if (p.hi > dhi || p.hi == dhi && p.lo >= dlo) {
        lo = (p.lo >> 1) | (p.hi << 31);
        hi = p.hi >> 1;
        e++;
    }
    /* Eight bits at a time: the remainder, times 2^8, still fits a word.
       The digit found with `dhi + 1` is never too large. */
    __tword by = (__tword)dhi + 1;
    unsigned long quotient = 0;
    for (int i = 0; i < 8; i++) {
        hi = hi * 256;
        lo = lo * 256;
        __tword digit = hi / by;
        hi = hi - digit * dhi;
        lo = lo - digit * dlo;
        hi = hi + HIGH(lo);
        lo = LOW(lo);
        while (hi > dhi || hi == dhi && lo >= dlo) {
            hi = hi - dhi;
            lo = lo - dlo;
            if (lo < 0) {
                lo = lo + 4294967296l;
                hi = hi - 1;
            }
            digit = digit + 1;
        }
        quotient = quotient << 8 | (unsigned)digit;
    }
    unsigned l = (unsigned)quotient;
    if (hi != 0 || lo != 0)
        l |= 1;
    return pack(sign, e, (unsigned)(quotient >> 32), l);
}

/* The order of `a` and `b`: -1, 0 or 1, and 1 if one is not a number. The
   compiler asks whether b < a for a > b, so that the answer is then no. */
int __cmpdf2(unsigned long a, unsigned long b) {
    unsigned ahi = (unsigned)(a >> 32), alo = (unsigned)a;
    unsigned bhi = (unsigned)(b >> 32), blo = (unsigned)b;
    __tword x = ahi & ~SIGN, y = bhi & ~SIGN, xlo = alo, ylo = blo;
    if (x > 0x7ff00000 || y > 0x7ff00000 || x == 0x7ff00000 && alo || y == 0x7ff00000 && blo)
        return 1;
    if (ahi & SIGN) { x = -x; xlo = -xlo; }
    if (bhi & SIGN) { y = -y; ylo = -ylo; }
    if (x == y) { x = xlo; y = ylo; }
    return x < y ? -1 : x > y;
}

int __cmpsf2(unsigned a, unsigned b) {
    __tword x = a & ~SIGN, y = b & ~SIGN;
    if (x > 0x7f800000 || y > 0x7f800000)
        return 1;
    if (a & SIGN) x = -x;
    if (b & SIGN) y = -y;
    return x < y ? -1 : x > y;
}

unsigned long __extendsfdf2(unsigned a) {
    unsigned sign = a & SIGN;
    int e = a >> 23 & 0xff;
    a &= 0x7fffff;
    if (e == 0xff)
        return a ? NAN_BITS : PAIR(sign | 0x7ff00000u, 0u);
    if (e == 0) {
        if (a == 0)
            return PAIR(sign, 0u);
        int n = zeros(a) - 8;
        a = a << n & 0x7fffff;
        e = 1 - n;
    }
    return PAIR(sign | (unsigned)(e + 896) << 20 | a >> 3, a << 29);
}

/* A float from 32 bits whose first one is 1 and worth 2^(e - 127), and from
   whether there are others below. */
static unsigned pack_float(unsigned sign, int e, unsigned m, unsigned more) {
    if (e <= 0) {
        int n = 1 - e;
        if (n > 31)
            return sign;
        more |= m << (32 - n);
        m >>= n;
        e = 1;
    }
    unsigned rest = m & 0xff;
    if (e >= 0xff)
        return sign | 0x7f800000u;
    m = (m >> 8) + ((unsigned)(e - 1) << 23);
    if (rest > 0x80 || rest == 0x80 && (more || (m & 1)))
        m++;
    return sign | m;
}

unsigned __truncdfsf2(unsigned long a) {
    unsigned hi = (unsigned)(a >> 32), lo = (unsigned)a;
    unsigned sign = hi & SIGN;
    int e = hi >> 20 & 0x7ff;
    hi &= 0xfffff;
    if (e == 0x7ff)
        return hi | lo ? 0x7fc00000u : sign | 0x7f800000u;
    if (e < 800)
        return sign;
    return pack_float(sign, e - 896, SIGN | hi << 11 | lo >> 21, lo << 11);
}

unsigned long __floatundidf(unsigned long v) {
    return v ? round_up(0, 1023 + 63, (unsigned)(v >> 32), (unsigned)v) : 0;
}

unsigned long __floatdidf(long v) {
    if (v >= 0)
        return __floatundidf(v);
    v = -v;
    return round_up(SIGN, 1023 + 63, (unsigned)((unsigned long)v >> 32), (unsigned)v);
}

static unsigned float_of(unsigned sign, unsigned long v) {
    unsigned hi = (unsigned)(v >> 32), lo = (unsigned)v;
    int e = 127 + 63;
    if (hi == 0) {
        if (lo == 0)
            return 0;
        hi = lo;
        lo = 0;
        e -= 32;
    }
    int n = zeros(hi);
    if (n) {
        hi = hi << n | lo >> (32 - n);
        lo <<= n;
    }
    return pack_float(sign, e - n, hi, lo);
}

unsigned __floatundisf(unsigned long v) { return float_of(0, v); }

unsigned __floatdisf(long v) {
    return v < 0 ? float_of(SIGN, -(unsigned long)v) : float_of(0, v);
}

/* The integer part of a double without its sign, if it is below 2^64. */
static unsigned long whole(unsigned hi, unsigned lo) {
    int e = (int)(hi >> 20 & 0x7ff) - 1023;
    if (e < 0)
        return 0;
    unsigned long m = PAIR((hi & 0xfffff) | 0x100000, lo);
    return e <= 52 ? m >> (52 - e) : m << (e - 52);
}

/* A value outside the type gives the nearest one inside, and NaN the
   largest. C leaves them undefined. */
long __fixdfdi(unsigned long a) {
    unsigned hi = (unsigned)(a >> 32), lo = (unsigned)a;
    if (a << 1 > 0xffe0000000000000ul)
        return 0x7fffffffffffffffl;
    if ((hi & ~SIGN) >= 0x43e00000u)
        return hi & SIGN ? -0x7fffffffffffffffl - 1 : 0x7fffffffffffffffl;
    long v = whole(hi, lo);
    return hi & SIGN ? -v : v;
}

unsigned long __fixunsdfdi(unsigned long a) {
    unsigned hi = (unsigned)(a >> 32), lo = (unsigned)a;
    if (a << 1 > 0xffe0000000000000ul)
        return 0xfffffffffffffffful;
    if (hi & SIGN)
        return 0;
    return hi >= 0x43f00000u ? 0xfffffffffffffffful : whole(hi, lo);
}
