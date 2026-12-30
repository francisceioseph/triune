/* math.c: <math.h> (ADR-0095).
 *
 * Every function that has no exact result works with more digits than a
 * double has: a value is then a pair, the sum of two doubles `hi` and `lo`
 * of which the second is what the first could not hold. So most results are
 * the double nearest to the true value, and nearly all others are its
 * neighbor. The methods are the usual ones: reduce the argument with a
 * table, and take a short polynomial for what is left. scripts/math_tables.py
 * computes the constants.
 *
 * Errors are told by errno, and by an infinity or NAN (C11 §7.12.1). There
 * are no exception flags, and one rounding.
 */
#include <errno.h>
#include <limits.h>
#include <math.h>
#include <stddef.h>
#include "math_tables.h"
#include "real.h"

#define TOP_BIT (1ul << 63)
#define INFINITE 0x7ff0000000000000ul
#define ONE_BITS 0x3ff0000000000000ul
#define FRACTION 0xffffffffffffful

int signgam;

static unsigned long bits(double x) {
    union real r;
    r.d = x;
    return r.u;
}

static double real(unsigned long u) {
    union real r;
    r.u = u;
    return r.d;
}

/* The bits of x without the sign. */
static unsigned long magnitude(double x) {
    return bits(x) & ~TOP_BIT;
}

static int negative(double x) {
    return bits(x) >> 63 != 0;
}

/* The result for an argument outside the domain. */
static double outside(void) {
    errno = EDOM;
    return NAN;
}

/* The result of a pole, or of an overflow. */
static double too_large(int neg) {
    errno = ERANGE;
    return neg ? -HUGE_VAL : HUGE_VAL;
}

/* ----- pairs ----- */

/* a + b exactly; b is the smaller one, or a is 0. */
static double quick_sum(double a, double b, double *lo) {
    double s = a + b;
    *lo = b - (s - a);
    return s;
}

/* a + b exactly. */
static double sum(double a, double b, double *lo) {
    return magnitude(a) >= magnitude(b) ? quick_sum(a, b, lo) : quick_sum(b, a, lo);
}

/* a * b exactly, if the result is far from the ends of the range. The
   product of the 53 bits of each has 106; those that a double loses are the
   difference of two numbers whose low 64 bits are enough. */
static double product(double a, double b, double *lo) {
    double p = a * b;
    unsigned long x = bits(a), y = bits(b), z = bits(p);
    *lo = 0;
    if (p == 0)
        return p;
    int ex = (int)(x >> 52) & 0x7ff, ey = (int)(y >> 52) & 0x7ff, ez = (int)(z >> 52) & 0x7ff;
    x = (x & FRACTION) | 1ul << 52;
    y = (y & FRACTION) | 1ul << 52;
    unsigned long m = (z & FRACTION) | 1ul << 52;
    int e = ex + ey - 1075;
    long rest = (long)(x * y - (m << (ez - e)));
    if (rest == 0)
        return p;
    unsigned long r = bits((double)rest);
    e += (int)(r >> 52 & 0x7ff) - 1075;
    if (e <= 0)
        return p;
    *lo = real((r & (TOP_BIT | FRACTION)) | (unsigned long)e << 52);
    if (negative(p))
        *lo = -*lo;
    return p;
}

/* (a + al) * (b + bl). */
static double times(double a, double al, double b, double bl, double *lo) {
    double e, p = product(a, b, &e);
    return quick_sum(p, e + (a * bl + al * b), lo);
}

/* (a + al) + (b + bl). */
static double plus(double a, double al, double b, double bl, double *lo) {
    double e, s = sum(a, b, &e);
    return quick_sum(s, e + (al + bl), lo);
}

/* (a + al) / (b + bl). */
static double over(double a, double al, double b, double bl, double *lo) {
    double q = a / b, e, p = product(q, b, &e);
    return quick_sum(q, (((a - p) - e) + (al - q * bl)) / b, lo);
}

/* The square root of x, which is above 0 and finite: bit by bit, so that the
   rounding is exact. */
static double root(double x) {
    unsigned long m = bits(x), q = 0, rest = 0;
    int e = (int)(m >> 52);
    m &= FRACTION;
    if (e == 0) {
        while (m >> 52 == 0) {
            m <<= 1;
            e--;
        }
        e++;
    }
    m |= 1ul << 52;
    e -= 1023;
    if (e & 1)
        m <<= 1;
    e = (e - (e & 1)) / 2;
    /* Two bits of m at a time, from the first, give one of the root. */
    m <<= 10;
    for (int i = 0; i < 54; i++) {
        rest = rest << 2 | m >> 62;
        m <<= 2;
        unsigned long t = q << 2 | 1;
        q <<= 1;
        if (rest >= t) {
            rest -= t;
            q |= 1;
        }
    }
    /* 54 bits: the last one rounds. A root is never half way. */
    q = (q >> 1) + (q & 1);
    return real(q + ((unsigned long)(e + 1022) << 52));
}

/* The square root of a pair above 0. */
static double root_of(double x, double xl, double *lo) {
    double s = root(x), e, p = product(s, s, &e);
    return quick_sum(s, ((x - p) - e + xl) / (s + s), lo);
}

/* (h + l) * 2^n, rounded once. */
static double scale(double h, double l, int n) {
    double e, v = quick_sum(h, l, &e);
    if (v == 0)
        return v;
    if (n < -1500) {
        /* In two steps, for 2^-n is to be a double below. */
        v = v * 0x1p-600;
        e = e * 0x1p-600;
        n += 600;
    }
    int k = ((int)(bits(v) >> 52) & 0x7ff) + n;
    if (k >= 0x7ff)
        return too_large(negative(v));
    if (k > 0)
        return real(bits(v) + ((unsigned long)(long)n << 52));
    /* Subnormal: a sum with the least normal number, scaled as v is, drops
       the bits that the result has no room for. */
    errno = ERANGE;
    if (k < -60)
        return negative(v) ? -0.0 : 0.0;
    double most = real((unsigned long)(1 - n) << 52);
    if (negative(v))
        most = -most;
    double r, s = quick_sum(most, v, &r);
    s = s + (r + e);
    /* s is 1 to 2 times `most`: the bits after its first are the result. */
    return real((bits(s) & TOP_BIT) | (bits(s) - ((unsigned long)(1 - n) << 52) & ~TOP_BIT));
}

double ldexp(double x, int n) {
    unsigned long m = magnitude(x);
    if (m == 0 || m >= INFINITE)
        return x;
    if (m >> 52 == 0) {
        /* All the bits of a subnormal number: as a whole number. */
        x = x * 0x1p54;
        n = n < -5000 ? -5000 : n - 54;
    }
    return scale(x, 0, n > 5000 ? 5000 : n < -5000 ? -5000 : n);
}

/* ----- parts of a number ----- */

double fabs(double x) {
    return real(magnitude(x));
}

double copysign(double x, double y) {
    return real(magnitude(x) | (bits(y) & TOP_BIT));
}

double nan(const char *tag) {
    (void)tag;
    return NAN;
}

int __fpclassify(double x) {
    unsigned long m = magnitude(x);
    if (m >= INFINITE)
        return m == INFINITE ? FP_INFINITE : FP_NAN;
    return m == 0 ? FP_ZERO : m >> 52 == 0 ? FP_SUBNORMAL : FP_NORMAL;
}

int __signbit(double x) {
    return negative(x);
}

double frexp(double x, int *e) {
    unsigned long m = magnitude(x);
    *e = 0;
    if (m == 0 || m >= INFINITE)
        return x;
    if (m >> 52 == 0) {
        x = x * 0x1p54;
        *e = -54;
    }
    *e += (int)(magnitude(x) >> 52) - 1022;
    return real((bits(x) & (TOP_BIT | FRACTION)) | 0x3fe0000000000000ul);
}

int ilogb(double x) {
    unsigned long m = magnitude(x);
    int e;
    if (m == 0 || m >= INFINITE) {
        errno = EDOM;
        return m == 0 ? FP_ILOGB0 : m == INFINITE ? INT_MAX : FP_ILOGBNAN;
    }
    frexp(x, &e);
    return e - 1;
}

double logb(double x) {
    unsigned long m = magnitude(x);
    if (m == 0)
        return too_large(1);
    return m >= INFINITE ? x * x : (double)ilogb(x);
}

double scalbn(double x, int n) {
    return ldexp(x, n);
}

double scalbln(double x, long n) {
    return ldexp(x, n > 5000 ? 5000 : n < -5000 ? -5000 : (int)n);
}

/* ----- whole numbers ----- */

double trunc(double x) {
    unsigned long u = bits(x);
    int e = (int)(u >> 52 & 0x7ff) - 1023;
    if (e < 0)
        return real(u & TOP_BIT);
    if (e >= 52)
        return x;
    return real(u & ~(FRACTION >> e));
}

double floor(double x) {
    double t = trunc(x);
    if (x < t)
        return t - 1;
    return t;
}

double ceil(double x) {
    double t = trunc(x);
    if (t < x)
        return negative(x) ? -0.0 : t + 1;
    return t;
}

double round(double x) {
    unsigned long u = bits(x);
    int e = (int)(u >> 52 & 0x7ff) - 1023;
    if (e >= 52)
        return x;
    if (e < -1)
        return real(u & TOP_BIT);
    if (e == -1)
        return copysign(1, x);
    /* Half a unit more, as bits: it may carry into the exponent. */
    u += 1ul << (51 - e);
    return real(u & ~(FRACTION >> e));
}

double rint(double x) {
    int e = (int)(bits(x) >> 52 & 0x7ff) - 1023;
    if (e >= 52)
        return x;
    double most = negative(x) ? -0x1p52 : 0x1p52;
    return copysign((x + most) - most, x);
}

double nearbyint(double x) {
    return rint(x);
}

/* x is whole. */
static long whole(double x) {
    if (!(fabs(x) < 0x1p63) && x != -0x1p63)
        errno = EDOM;
    return (long)x;
}

long lrint(double x) { return whole(rint(x)); }
long lround(double x) { return whole(round(x)); }
long long llrint(double x) { return whole(rint(x)); }
long long llround(double x) { return whole(round(x)); }

double modf(double x, double *w) {
    *w = trunc(x);
    return magnitude(x) == INFINITE ? copysign(0, x) : copysign(x - *w, x);
}

/* The rest of |x| / |y|, and the last bits of the quotient. y is not 0. */
static double rest_of(double x, double y, unsigned *quotient) {
    int ex, ey;
    *quotient = 0;
    x = fabs(x);
    y = fabs(y);
    if (x < y)
        return x;
    x = frexp(x, &ex);
    y = frexp(y, &ey);
    unsigned long a = (unsigned long)(x * 0x1p53), b = (unsigned long)(y * 0x1p53);
    unsigned q = 0;
    for (int n = ex - ey;; n -= 11) {
        /* a is below 2 b at first, and then below b times 2^11. */
        q += (unsigned)(a / b);
        a %= b;
        if (n <= 0)
            break;
        int k = n < 11 ? n : 11;
        a <<= k;
        q <<= k;
    }
    *quotient = q;
    return ldexp((double)a, ey - 53);
}

static int no_rest(double x, double y) {
    return isnan(x) || isnan(y) || magnitude(x) == INFINITE || y == 0;
}

double fmod(double x, double y) {
    unsigned q;
    if (no_rest(x, y))
        return isnan(x) || isnan(y) ? NAN : outside();
    return copysign(rest_of(x, y, &q), x);
}

double remquo(double x, double y, int *quotient) {
    unsigned q;
    *quotient = 0;
    if (no_rest(x, y))
        return isnan(x) || isnan(y) ? NAN : outside();
    double r = rest_of(x, y, &q), b = fabs(y);
    /* The nearest whole quotient, and the even one of two. Twice r may be
       too large, and half of b too small. */
    if (b < 0x1p-1000 ? r + r > b || (r + r == b && (q & 1))
                      : r > 0.5 * b || (r == 0.5 * b && (q & 1))) {
        r -= b;
        q++;
    }
    q &= 0x7fffffff;
    *quotient = negative(x) != negative(y) ? -(int)q : (int)q;
    return negative(x) ? -r : r;
}

double remainder(double x, double y) {
    int q;
    return remquo(x, y, &q);
}

/* ----- neighbors, differences, the larger one ----- */

double nextafter(double x, double y) {
    if (isnan(x) || isnan(y))
        return NAN;
    if (x == y)
        return y;
    if (x == 0)
        return copysign(real(1), y);
    unsigned long u = bits(x);
    u = (x < y) == !negative(x) ? u + 1 : u - 1;
    int e = (int)(u >> 52) & 0x7ff;
    if (e == 0 || e == 0x7ff)
        errno = ERANGE;
    return real(u);
}

float nextafterf(float x, float y) {
    union real32 r;
    if (isnan(x) || isnan(y))
        return NAN;
    if (x == y)
        return y;
    r.f = x;
    if (x == 0) {
        r.u = 1;
        return y < 0 ? -r.f : r.f;
    }
    r.u = (x < y) == (r.u >> 31 == 0) ? r.u + 1 : r.u - 1;
    int e = (int)(r.u >> 23) & 0xff;
    if (e == 0 || e == 0xff)
        errno = ERANGE;
    return r.f;
}

double fdim(double x, double y) {
    if (isnan(x) || isnan(y))
        return NAN;
    if (x <= y)
        return 0;
    double d = x - y;
    if (magnitude(d) == INFINITE && magnitude(x) != INFINITE && magnitude(y) != INFINITE)
        errno = ERANGE;
    return d;
}

double fmax(double x, double y) {
    if (isnan(x))
        return y;
    if (x == y)
        return negative(x) ? y : x;
    return x < y ? y : x;
}

double fmin(double x, double y) {
    if (isnan(x))
        return y;
    if (x == y)
        return negative(x) ? x : y;
    return y < x ? y : x;
}

/* ----- a product and a sum with one rounding ----- */

/* The limbs of fma: 256 bits, the first limb the lowest. The product stands
   at bit 64, so that a summand below it still has room for its bits. */
#define FMA 8

static void put(unsigned *to, unsigned long m, int at) {
    int limb = at / 32, shift = at % 32;
    unsigned long lo = m << shift, hi = shift ? m >> (64 - shift) : 0;
    unsigned v[3];
    v[0] = (unsigned)lo;
    v[1] = (unsigned)(lo >> 32);
    v[2] = (unsigned)hi;
    __tword carry = 0;
    for (int i = limb; i < FMA; i++) {
        __tword s = (__tword)to[i] + carry;
        if (i - limb < 3)
            s = s + v[i - limb];
        to[i] = (unsigned)s;
        carry = s > 4294967295l ? 1 : 0;
    }
}

/* m and e with |x| = m * 2^e. */
static unsigned long mantissa(double x, int *e) {
    unsigned long u = magnitude(x);
    *e = (int)(u >> 52);
    u &= FRACTION;
    if (*e != 0)
        u |= 1ul << 52;
    else
        *e = 1;
    *e -= 1075;
    return u;
}

double fma(double x, double y, double z) {
    if (magnitude(x) >= INFINITE || magnitude(y) >= INFINITE || x == 0 || y == 0) {
        double p = x * y, r = p + z;
        return !isnan(x) && !isnan(y) && (isnan(p) || (isnan(r) && !isnan(z))) ? outside() : r;
    }
    if (magnitude(z) >= INFINITE)
        return z; /* even if x * y alone were too large */
    int ex, ey, ez, neg = negative(x) != negative(y);
    unsigned long a = mantissa(x, &ex), b = mantissa(y, &ey), c = mantissa(z, &ez);
    int e = ex + ey - 64; /* of bit 0 */
    unsigned n[FMA], s[FMA];
    for (int i = 0; i < FMA; i++)
        n[i] = s[i] = 0;
    unsigned long mask = 0xffffffff, al = a & mask, ah = a >> 32, bl = b & mask, bh = b >> 32;
    put(n, al * bl, 64);
    put(n, al * bh, 96);
    put(n, ah * bl, 96);
    put(n, ah * bh, 128);
    int at = ez - e;
    if (c != 0 && at > 200) {
        /* z is so much larger that the product only breaks a tie. */
        for (int i = 0; i < FMA; i++)
            n[i] = 0;
        n[0] = 1;
        e = ez - 100;
        at = 100;
    }
    if (at < 0) {
        /* Of a z so small, all that counts is that it is there. */
        int gone = -at;
        unsigned long kept = gone > 63 ? 0 : c >> gone;
        c = kept | ((gone > 63 ? c : c & ((1ul << gone) - 1)) != 0);
        at = 0;
    }
    put(s, c, at);
    if (neg != negative(z) && c != 0) {
        /* The difference, and the sign of the larger one. */
        int i = FMA - 1;
        while (i > 0 && n[i] == s[i])
            i--;
        if (n[i] == s[i])
            return 0;
        unsigned *p = n, *q = s;
        if (n[i] < s[i]) {
            p = s;
            q = n;
            neg = !neg;
        }
        __tword borrow = 0;
        for (i = 0; i < FMA; i++) {
            __tword d = (__tword)p[i] - q[i] - borrow;
            borrow = d < 0 ? 1 : 0;
            n[i] = (unsigned)d;
        }
    } else {
        put(n, c, at);
    }
    int top = FMA - 1;
    while (n[top] == 0)
        top--;
    /* The first 64 bits at least that are not all 0, and the others as one. */
    unsigned long m = n[top];
    e += 32 * top;
    unsigned more = 0;
    for (int i = top - 1; i >= 0; i--) {
        if (i >= top - 1) {
            m = m << 32 | n[i];
            e -= 32;
        } else if (i == top - 2) {
            int room = 0;
            while (room < 32 && m >> (63 - room) == 0)
                room++;
            if (room > 0) {
                m = m << room | (unsigned long)n[i] >> (32 - room);
                e -= room;
            }
            more |= room < 32 ? n[i] << room : 0;
        } else {
            more |= n[i];
        }
    }
    if (more)
        m |= 1;
    double r = __nearest(m, e, 53);
    return neg ? -r : r;
}

/* ----- exponentials ----- */

/* e^(x + xl) = 2^k (h + l), where h is 1 to 2 or a little less. */
static double exponential(double x, double xl, double *lo, int *k) {
    /* The nearest whole number, as the last bits of a large one. */
    double t = x * EXP_PER_LN2 + 0x1.8p52, n = t - 0x1.8p52;
    int i = (int)(unsigned)bits(t);
    double rl, r = quick_sum(x - n * EXP_STEP, -(n * EXP_STEP_LO), &rl);
    rl += xl;
    const double *p = exp_poly;
    double s = r * r * (p[0] + r * (p[1] + r * (p[2] + r * (p[3] + r * (p[4] + r * p[5]))))) + (rl + r * rl);
    *k = i >> 6;
    i = (i & 63) * 2;
    double h = exp_table[i], e, m = product(h, r, &e);
    double g, v = quick_sum(h, m, &g);
    return quick_sum(v, g + (e + exp_table[i + 1] + h * s), lo);
}

/* e^(x + xl), for any x but NAN. */
static double power_of_e(double x, double xl) {
    double l;
    int k;
    if (x > 710)
        return too_large(0);
    if (x < -746) {
        errno = ERANGE;
        return 0;
    }
    double h = exponential(x, xl, &l, &k);
    return scale(h, l, k);
}

double exp(double x) {
    unsigned long m = magnitude(x);
    if (m >= INFINITE)
        return m > INFINITE ? NAN : negative(x) ? 0 : x;
    if (m < 0x3c90000000000000ul)
        return 1 + x;
    return power_of_e(x, 0);
}

double exp2(double x) {
    unsigned long m = magnitude(x);
    if (m >= INFINITE)
        return m > INFINITE ? NAN : negative(x) ? 0 : x;
    if (m < 0x3c90000000000000ul)
        return 1 + x;
    if (x >= 1024)
        return too_large(0);
    if (x < -1080) {
        errno = ERANGE;
        return 0;
    }
    /* The whole part is exact. */
    double n = rint(x), l, h = product(x - n, LN2_HI, &l);
    int k;
    h = exponential(h, l + (x - n) * LN2_LO, &l, &k);
    return scale(h, l, k + (int)n);
}

/* e^(x + xl) - 1, for x up to 709 or so. */
static double exponential_minus_1(double x, double xl, double *lo) {
    if (magnitude(x) < 0x3f70000000000000ul) {
        /* So small that 1 would hide it. */
        const double *p = exp_poly;
        double e, q = product(x, x, &e);
        double s = q * x * (p[1] + x * (p[2] + x * (p[3] + x * (p[4] + x * p[5]))));
        double t, h = quick_sum(x, 0.5 * q, &t);
        return quick_sum(h, t + (0.5 * e + s + xl + x * xl), lo);
    }
    double l;
    int k;
    double h = exponential(x, xl, &l, &k);
    if (k < -200) {
        *lo = 0;
        return -1;
    }
    h = real(bits(h) + ((unsigned long)(long)k << 52));
    if (magnitude(l) >> 52 > 300)
        l = real(bits(l) + ((unsigned long)(long)k << 52));
    else
        l = 0;
    return plus(h, l, -1, 0, lo);
}

double expm1(double x) {
    unsigned long m = magnitude(x);
    double l;
    if (m >= INFINITE)
        return m > INFINITE ? NAN : negative(x) ? -1 : x;
    if (m < 0x3c90000000000000ul)
        return x;
    if (x > 709)
        return power_of_e(x, 0);
    return exponential_minus_1(x, 0, &l);
}

double sinh(double x) {
    unsigned long m = magnitude(x);
    if (m >= INFINITE || m < 0x3e30000000000000ul)
        return x != x ? NAN : x;
    double a = fabs(x), l, h;
    if (a > 40) {
        int k;
        if (a > 711)
            return too_large(negative(x));
        h = exponential(a, 0, &l, &k);
        h = scale(h, l, k - 1);
    } else {
        /* With e = e^a - 1: (e + e / (e + 1)) / 2. */
        double ql, tl, e = exponential_minus_1(a, 0, &l), t = plus(e, l, 1, 0, &tl);
        double q = over(e, l, t, tl, &ql);
        h = 0.5 * plus(e, l, q, ql, &l);
    }
    return negative(x) ? -h : h;
}

double cosh(double x) {
    if (magnitude(x) >= INFINITE)
        return x != x ? NAN : fabs(x);
    double l, a = fabs(x);
    int k;
    if (a > 711)
        return too_large(0);
    double h = exponential(a, 0, &l, &k);
    if (a > 40)
        return scale(h, l, k - 1);
    double by = real((unsigned long)(k + 1022) << 52);
    h *= by;
    l *= by;
    double ql, q = over(0.25, 0, h, l, &ql);
    return plus(h, l, q, ql, &l);
}

double tanh(double x) {
    unsigned long m = magnitude(x);
    if (m > INFINITE)
        return NAN;
    if (m < 0x3e30000000000000ul)
        return x;
    double a = fabs(x), l, tl;
    if (a > 22)
        return negative(x) ? -1 : 1;
    double e = exponential_minus_1(a + a, 0, &l), t = plus(e, l, 2, 0, &tl);
    a = over(e, l, t, tl, &l);
    return negative(x) ? -a : a;
}

/* ----- logarithms ----- */

/* log(x + xl) without the k of 2^k, which is an exact multiple of LOG_LN2;
   x is above 0 and finite. */
static double log_part(double x, double xl, double *lo, int *k) {
    unsigned long u = bits(x);
    *k = 0;
    if (u >> 52 == 0) {
        x = x * 0x1p54;
        xl = 0;
        u = bits(x);
        *k = -54;
    }
    unsigned long t = u - LOG_START;
    int i = (int)(t >> 45) & 127, e = (int)((long)t >> 52);
    *k += e;
    double z = real(u - ((unsigned long)(long)e << 52));
    const double *row = &log_table[3 * i];
    /* r = z / c - 1 exactly: 1 / c has 10 bits, and each half of z 27. */
    double top = real(bits(z) & ~0x7fffffful);
    double rl, r = sum(top * row[0] - 1, (z - top) * row[0], &rl);
    if (xl != 0) {
        double by = real((unsigned long)(1023 - e) << 52);
        r = plus(r, rl, xl * by * row[0], 0, &rl);
    }
    const double *p = log_poly;
    double e1, q = product(r, r, &e1);
    double s = q * r
        * (p[0] + r * (p[1] + r * (p[2] + r * (p[3] + r * (p[4] + r * (p[5] + r * (p[6] + r * p[7])))))));
    double tl, h = quick_sum(r, -0.5 * q, &tl);
    h = quick_sum(h, tl + (rl - r * rl - 0.5 * e1 + s), &tl);
    return plus(row[1], row[2], h, tl, lo);
}

static double logarithm(double x, double xl, double *lo) {
    int k;
    double l, h = log_part(x, xl, &l, &k);
    if (k == 0) {
        *lo = l;
        return h;
    }
    return plus(k * LOG_LN2, k * LOG_LN2_LO, h, l, lo);
}

/* Whether log x has no other answer than *r. */
static int no_log(double x, double *r) {
    if (x > 0 && x < HUGE_VAL)
        return 0;
    *r = isnan(x) ? NAN : x == 0 ? too_large(1) : x < 0 ? outside() : x;
    return 1;
}

double log(double x) {
    double r, l;
    return no_log(x, &r) ? r : logarithm(x, 0, &l);
}

double log2(double x) {
    double r, l;
    int k;
    if (no_log(x, &r))
        return r;
    double h = log_part(x, 0, &l, &k);
    h = times(h, l, INV_LN2_HI, INV_LN2_LO, &l);
    return plus(k, 0, h, l, &l);
}

double log10(double x) {
    double r, l, tl;
    int k;
    if (no_log(x, &r))
        return r;
    double h = log_part(x, 0, &l, &k);
    h = times(h, l, INV_LN10_HI, INV_LN10_LO, &l);
    double t = times(k, 0, LOG10_2_HI, LOG10_2_LO, &tl);
    return plus(t, tl, h, l, &l);
}

/* log(1 + x + xl). */
static double logarithm_plus_1(double x, double xl, double *lo) {
    double l, h = sum(1, x, &l);
    return logarithm(h, l + xl, lo);
}

double log1p(double x) {
    double r, l;
    if (magnitude(x) < 0x3ca0000000000000ul)
        return x;
    if (!(x > -1 && x < HUGE_VAL)) {
        no_log(x == -1 ? 0 : x, &r);
        return r;
    }
    return logarithm_plus_1(x, 0, &l);
}

double asinh(double x) {
    unsigned long m = magnitude(x);
    if (m >= INFINITE || m < 0x3e30000000000000ul)
        return x != x ? NAN : x;
    double a = fabs(x), l, h;
    if (a > 0x1p30) {
        h = logarithm(a, 0, &l);
        h = plus(h, l, LN2_HI, LN2_LO, &l);
    } else {
        /* log(1 + a + a^2 / (1 + sqrt(1 + a^2))) */
        double ql, sl, q = product(a, a, &ql), s = plus(1, 0, q, ql, &sl);
        s = root_of(s, sl, &sl);
        s = plus(s, sl, 1, 0, &sl);
        q = over(q, ql, s, sl, &ql);
        q = plus(a, 0, q, ql, &ql);
        h = logarithm_plus_1(q, ql, &l);
    }
    return negative(x) ? -h : h;
}

double acosh(double x) {
    if (isnan(x) || x == HUGE_VAL)
        return x;
    if (x < 1)
        return outside();
    double l, h;
    if (x > 0x1p30) {
        h = logarithm(x, 0, &l);
        return plus(h, l, LN2_HI, LN2_LO, &l);
    }
    if (x == 1)
        return 0;
    /* With t = x - 1: log(1 + t + sqrt(t (t + 2))). */
    double t = x - 1, tl, w = sum(t, 2, &tl);
    w = times(t, 0, w, tl, &tl);
    w = root_of(w, tl, &tl);
    w = plus(w, tl, t, 0, &tl);
    return logarithm_plus_1(w, tl, &l);
}

double atanh(double x) {
    unsigned long m = magnitude(x);
    if (m > INFINITE)
        return NAN;
    if (m >= ONE_BITS)
        return m == ONE_BITS ? too_large(negative(x)) : outside();
    if (m < 0x3e30000000000000ul)
        return x;
    double a = fabs(x), tl, t = sum(1, -a, &tl), l;
    t = over(a + a, 0, t, tl, &tl);
    double h = 0.5 * logarithm_plus_1(t, tl, &l);
    return negative(x) ? -h : h;
}

/* ----- powers and roots ----- */

/* 0 if y is not whole, 1 if it is odd, 2 if it is even. */
static int parity(double y) {
    int e = (int)(magnitude(y) >> 52) - 1023;
    if (e < 0)
        return 0;
    if (e > 52)
        return 2;
    unsigned long m = (bits(y) & FRACTION) | 1ul << 52, unit = 1ul << (52 - e);
    return m & (unit - 1) ? 0 : m & unit ? 1 : 2;
}

double pow(double x, double y) {
    if (y == 0 || x == 1)
        return 1;
    if (isnan(x) || isnan(y))
        return NAN;
    double a = fabs(x);
    int kind = parity(y), neg = negative(x) && kind == 1;
    if (a == 0 && y == -HUGE_VAL)
        return too_large(0);
    if (magnitude(y) == INFINITE)
        return a == 1 ? 1 : (a > 1) == (y > 0) ? HUGE_VAL : 0;
    if (a == 0) {
        if (y < 0)
            return too_large(neg);
        return neg ? -0.0 : 0;
    }
    if (a == HUGE_VAL) {
        double r = y > 0 ? HUGE_VAL : 0;
        return neg ? -r : r;
    }
    if (x < 0 && kind == 0)
        return outside();
    double r;
    if (a == 1) {
        r = 1;
    } else if (fabs(y) > 0x1p65) {
        /* Even for the number nearest to 1. */
        r = power_of_e((a > 1) == (y > 0) ? 1000 : -1000, 0);
    } else if (fabs(y) < 0x1p-66) {
        r = 1;
    } else {
        double l, h = logarithm(a, 0, &l), e, p = product(h, y, &e);
        r = power_of_e(p, e + l * y);
    }
    return neg ? -r : r;
}

double sqrt(double x) {
    if (x == 0 || x != x || x == HUGE_VAL)
        return x;
    return x < 0 ? outside() : root(x);
}

double cbrt(double x) {
    unsigned long m = magnitude(x);
    if (m == 0 || m >= INFINITE)
        return x;
    int e;
    double a = fabs(frexp(x, &e));
    /* a is 1/8 to 1, and e a multiple of 3. */
    int three = (e + 3000) % 3;
    if (three != 0) {
        a = ldexp(a, three - 3);
        e += 3 - three;
    }
    double t = 0.38 + a * (0.95 - 0.33 * a);
    for (int i = 0; i < 3; i++) {
        double c = t * t * t;
        t = t * (c + a + a) / (c + c + a);
    }
    double sl, s = product(t, t, &sl), cl, c = times(s, sl, t, 0, &cl);
    t = t + ((a - c) - cl) / (3 * s);
    return copysign(ldexp(t, e / 3), x);
}

double hypot(double x, double y) {
    if (magnitude(x) == INFINITE || magnitude(y) == INFINITE)
        return HUGE_VAL;
    if (isnan(x) || isnan(y))
        return NAN;
    x = fabs(x);
    y = fabs(y);
    if (x < y) {
        double t = x;
        x = y;
        y = t;
    }
    if (y == 0)
        return x;
    int e, f;
    x = frexp(x, &e);
    frexp(y, &f);
    if (e - f > 60)
        return ldexp(x, e);
    y = ldexp(y, -e);
    double al, a = product(x, x, &al), bl, b = product(y, y, &bl);
    a = plus(a, al, b, bl, &al);
    a = root_of(a, al, &al);
    return scale(a, al, e);
}

/* ----- circular functions ----- */

/* 32 bits of a number, from bit `at`. */
static unsigned window(const unsigned *p, int n, int at) {
    int i = at / 32, s = at % 32;
    unsigned lo = i < n ? p[i] : 0, hi = i + 1 < n ? p[i + 1] : 0;
    return s == 0 ? lo : lo >> s | hi << (32 - s);
}

#define WORDS 7

/* x = n pi / 2 + r + *lo with |r| up to pi / 4 or a little more; returns r.
   x is finite. The product of x and 2 / pi is needed only from the bits
   worth 2 on: those before them are whole turns. */
static double reduce(double x, double *lo, int *n) {
    *n = 0;
    *lo = 0;
    if (magnitude(x) <= 0x3fe921fb54442d18ul)
        return x;
    int e;
    unsigned long m = mantissa(x, &e);
    int first = e < 2 ? 0 : (e - 2) / 32;
    unsigned p[WORDS + 2], ml = (unsigned)m, mh = (unsigned)(m >> 32);
    unsigned long carry = 0;
    p[0] = 0;
    unsigned last = 0;
    /* From the lowest word of 2 / pi up. */
    for (int i = 0; i < WORDS; i++) {
        unsigned w = two_over_pi[first + WORDS - 1 - i];
        unsigned long a = (unsigned long)w * ml + last;
        unsigned long s = (a & 0xffffffff) + (carry & 0xffffffff);
        p[i] = (unsigned)s;
        unsigned long b = (unsigned long)w * mh;
        /* What the next word gets from this one. */
        last = (unsigned)(a >> 32);
        carry = b + (carry >> 32) + (s >> 32);
    }
    carry += last;
    p[WORDS] = (unsigned)carry;
    p[WORDS + 1] = (unsigned)(carry >> 32);
    /* The place of the point in p. */
    int point = 32 * (first + WORDS) - e, q = (int)(window(p, WORDS + 2, point) & 3);
    unsigned a[4];
    for (int i = 0; i < 4; i++)
        a[i] = window(p, WORDS + 2, point - 32 * (i + 1));
    int neg = a[0] >> 31 != 0;
    if (neg) {
        /* Nearer to the next multiple: 1 - f. */
        q++;
        for (int i = 0; i < 4; i++)
            a[i] = ~a[i];
        a[3] |= 1;
    }
    double l, h = quick_sum(a[0] * 0x1p-32, a[1] * 0x1p-64, &l);
    h = quick_sum(h, l + a[2] * 0x1p-96, &l);
    h = quick_sum(h, l + a[3] * 0x1p-128, &l);
    h = times(h, l, HALF_PI_HI, HALF_PI_LO, lo);
    if (neg != negative(x)) {
        h = -h;
        *lo = -*lo;
    }
    *n = negative(x) ? -q & 3 : q & 3;
    return h;
}

/* The sine and the cosine of r + rl for |r| up to pi / 4: a large part, and
   *lo to add. */
static double sine(double r, double rl, double *lo) {
    const double *p = sin_poly;
    double z = r * r;
    double s = p[1] + z * (p[2] + z * (p[3] + z * (p[4] + z * p[5])));
    *lo = z * r * (p[0] + z * s) + (rl - 0.5 * z * rl);
    return r;
}

static double cosine(double r, double rl, double *lo) {
    const double *p = cos_poly;
    double e, z = product(r, r, &e);
    double c = p[0] + z * (p[1] + z * (p[2] + z * (p[3] + z * (p[4] + z * p[5]))));
    double t, h = quick_sum(1, -0.5 * z, &t);
    *lo = t + (z * z * c - 0.5 * e - r * rl);
    return h;
}

/* sin(x + n pi / 2). */
static double circular(double x, int n) {
    double l;
    int q;
    if (magnitude(x) >= INFINITE)
        return isnan(x) ? NAN : outside();
    double r = reduce(x, &l, &q);
    q += n;
    double v = q & 1 ? cosine(r, l, &l) : sine(r, l, &l);
    v = v + l;
    return q & 2 ? -v : v;
}

double sin(double x) {
    return magnitude(x) < 0x3e40000000000000ul ? x : circular(x, 0);
}

double cos(double x) {
    return circular(x, 1);
}

double tan(double x) {
    double l, sl, cl;
    int n;
    if (magnitude(x) >= INFINITE)
        return isnan(x) ? NAN : outside();
    if (magnitude(x) < 0x3e40000000000000ul)
        return x;
    double r = reduce(x, &l, &n);
    double c = cosine(r, l, &cl), s = sine(r, l, &sl);
    s = quick_sum(s, sl, &sl);
    c = quick_sum(c, cl, &cl);
    return n & 1 ? -over(c, cl, s, sl, &l) : over(s, sl, c, cl, &l);
}

/* The angle of the point (x + xl, y + yl), neither of them below 0 and not
   both 0: 0 to pi / 2. They are near enough to 1 that nothing overflows. */
static double angle(double y, double yl, double x, double xl, double *lo) {
    int swap = y > x;
    if (swap) {
        double t = x;
        x = y;
        y = t;
        t = xl;
        xl = yl;
        yl = t;
    }
    /* atan(y / x) = atan(i / 16) + atan((y - c x) / (x + c y)) */
    double at = y / x * 16 + 0x1.8p52;
    int i = (int)(unsigned)bits(at);
    double t, tl;
    if (i == 0) {
        t = over(y, yl, x, xl, &tl);
    } else {
        double c = (at - 0x1.8p52) * 0.0625, pl, p = product(c, x, &pl), ql, q = product(c, y, &ql);
        double nl, n = plus(y, yl, -p, -pl - c * xl, &nl), dl, d = plus(x, xl, q, ql + c * yl, &dl);
        t = over(n, nl, d, dl, &tl);
    }
    const double *p = atan_poly;
    double z = t * t;
    tl += t * z * (p[0] + z * (p[1] + z * (p[2] + z * (p[3] + z * (p[4] + z * p[5])))));
    t = plus(atan_table[2 * i], atan_table[2 * i + 1], t, tl, &tl);
    if (swap)
        t = plus(HALF_PI_HI, HALF_PI_LO, -t, -tl, &tl);
    *lo = tl;
    return t;
}

double atan2(double y, double x) {
    if (isnan(x) || isnan(y))
        return NAN;
    double a = fabs(y), b = fabs(x), l, r;
    if (a == HUGE_VAL && b == HUGE_VAL)
        a = b = 1;
    if (a == 0) {
        r = negative(x) ? PI_HI : 0;
        return copysign(r, y);
    }
    if (b == 0 || a == HUGE_VAL)
        return copysign(HALF_PI_HI, y);
    if (b == HUGE_VAL)
        return copysign(negative(x) ? PI_HI : 0, y);
    int ea, eb;
    double fa = frexp(a, &ea), fb = frexp(b, &eb);
    if (ea - eb > 64) {
        r = HALF_PI_HI;
    } else if (ea - eb < -64) {
        r = negative(x) ? PI_HI : ldexp(fa / fb, ea - eb);
        if (r == 0)
            errno = ERANGE;
    } else {
        if (ea > eb)
            fb = ldexp(fb, eb - ea);
        else
            fa = ldexp(fa, ea - eb);
        r = angle(fa, 0, fb, 0, &l);
        if (negative(x))
            r = plus(PI_HI, PI_LO, -r, -l, &l);
    }
    return copysign(r, y);
}

double atan(double x) {
    return magnitude(x) < 0x3e40000000000000ul ? x : atan2(x, 1);
}

/* sqrt(1 - x^2), for |x| below 1. */
static double other_side(double x, double *lo) {
    double l, p = product(x, x, &l);
    p = plus(1, 0, -p, -l, &l);
    return root_of(p, l, lo);
}

double asin(double x) {
    double a = fabs(x), l, c;
    if (!(a < 1))
        return a == 1 ? copysign(HALF_PI_HI, x) : isnan(x) ? NAN : outside();
    if (a < 0x1p-27)
        return x;
    c = other_side(a, &l);
    return copysign(angle(a, 0, c, l, &l), x);
}

double acos(double x) {
    double a = fabs(x), l, s;
    if (!(a < 1))
        return x == 1 ? 0 : x == -1 ? PI_HI : isnan(x) ? NAN : outside();
    if (a < 0x1p-60)
        return HALF_PI_HI;
    s = other_side(a, &l);
    double r = angle(s, l, a, 0, &l);
    return x < 0 ? plus(PI_HI, PI_LO, -r, -l, &l) : r;
}

/* ----- the error function and gamma ----- */

static double polynomial(const double *p, int n, double x) {
    double v = p[--n];
    while (n > 0)
        v = v * x + p[--n];
    return v;
}

#define POLYNOMIAL(p, x) polynomial(p, (int)(sizeof(p) / sizeof((p)[0])), x)

/* erfc x for x from 0.75 to 28. */
static double erfc_far(double x) {
    double t = 1 / x, g;
    if (x < 1)
        g = POLYNOMIAL(erfc_poly_0, t - ERFC_MIDDLE_0);
    else if (x < 1.375)
        g = POLYNOMIAL(erfc_poly_1, t - ERFC_MIDDLE_1);
    else if (x < 2)
        g = POLYNOMIAL(erfc_poly_2, t - ERFC_MIDDLE_2);
    else if (x < 3.5)
        g = POLYNOMIAL(erfc_poly_3, t - ERFC_MIDDLE_3);
    else if (x < 6.5)
        g = POLYNOMIAL(erfc_poly_4, t - ERFC_MIDDLE_4);
    else
        g = POLYNOMIAL(erfc_poly_5, t - ERFC_MIDDLE_5);
    double l, q = product(x, x, &l), ql;
    int k;
    double h = exponential(-q, -l, &l, &k);
    g = over(g, 0, x, 0, &ql);
    h = times(h, l, g, ql, &l);
    return scale(h, l, k);
}

double erf(double x) {
    unsigned long m = magnitude(x);
    if (m > INFINITE)
        return NAN;
    double a = fabs(x);
    if (a < 0.75)
        return m < 0x3e30000000000000ul ? x + x * erf_poly[0] : x + x * POLYNOMIAL(erf_poly, x * x);
    return copysign(a > 6 ? 1 : 1 - erfc_far(a), x);
}

double erfc(double x) {
    if (isnan(x))
        return NAN;
    if (x <= -6)
        return 2;
    if (x > 27.3) {
        if (x != HUGE_VAL)
            errno = ERANGE;
        return 0;
    }
    if (x <= -0.75)
        return 2 - erfc_far(-x);
    if (x >= 0.75)
        return erfc_far(x);
    double t = x * POLYNOMIAL(erf_poly, x * x);
    return x < 0.25 ? 1 - (x + t) : 0.5 - ((x - 0.5) + t);
}

/* log gamma(x), for x from 8. */
static double stirling_log(double x, double xl, double *lo) {
    double l, h = logarithm(x, xl, &l), t = 1 / x, tl, bl, b = sum(x, -0.5, &bl);
    double s = t * POLYNOMIAL(stirling, t * t);
    h = times(h, l, b, bl + xl, &l);
    h = plus(h, l, -x, -xl, &l);
    t = plus(HALF_LOG_2PI_HI, HALF_LOG_2PI_LO, s, 0, &tl);
    return plus(h, l, t, tl, lo);
}

/* x (x + 1) ... up to the last factor below 8, and what comes after it. */
static double rising(double *x, double *xl, double *lo) {
    double p = 1, pl = 0;
    while (*x < 8) {
        p = times(p, pl, *x, *xl, &pl);
        *x = plus(*x, *xl, 1, 0, xl);
    }
    *lo = pl;
    return p;
}

/* sin(pi x) / pi, for an x that is not whole. */
static double sine_of_turns(double x, double *lo) {
    double n = rint(x), r = x - n, l, h, k = 1;
    if (fabs(r) > 0.25) {
        /* The cosine of what is missing to a half. */
        double c = 0.5 - fabs(r);
        h = times(c, 0, PI_HI, PI_LO, &l);
        h = cosine(h, l, &l);
        k = copysign(1, r);
    } else {
        h = times(r, 0, PI_HI, PI_LO, &l);
        h = sine(h, l, &l);
    }
    h = quick_sum(h, l, &l);
    if (parity(n) == 1)
        k = -k;
    return over(k * h, k * l, PI_HI, PI_LO, lo);
}

double lgamma(double x) {
    signgam = 1;
    if (magnitude(x) >= INFINITE)
        return isnan(x) ? NAN : HUGE_VAL;
    if (x == 0 || (x < 0 && trunc(x) == x)) {
        if (x == 0 && negative(x))
            signgam = -1;
        return too_large(0);
    }
    double l, h, a = fabs(x);
    if (a < 0x1p-60) {
        signgam = negative(x) ? -1 : 1;
        return -logarithm(a, 0, &l);
    }
    if (x < 0) {
        /* gamma(x) = 1 / (|x| gamma(|x|) sin(pi x) / pi) */
        double sl, s = sine_of_turns(x, &sl);
        if (s < 0)
            signgam = -1;
        s = times(fabs(s), s < 0 ? -sl : sl, a, 0, &sl);
        h = logarithm(s, sl, &l);
        if (a >= 8) {
            double gl, g = stirling_log(a, 0, &gl);
            return -plus(h, l, g, gl, &l);
        }
        double xl = 0, pl, y = a, p = rising(&y, &xl, &pl), gl, g = stirling_log(y, xl, &gl);
        p = logarithm(p, pl, &pl);
        g = plus(g, gl, -p, -pl, &gl);
        return -plus(h, l, g, gl, &l);
    }
    if (x >= 0.75 && x < 2.5) {
        double u = x - 1, v = x - 2;
        /* The 0 makes a -0 of x = 1 a 0. */
        return u * v * (x < 1.5 ? POLYNOMIAL(lgamma_low, u) : POLYNOMIAL(lgamma_high, v)) + 0.0;
    }
    if (x >= 0x1p60) {
        h = logarithm(x, 0, &l) - 1;
        return h * x;
    }
    if (x >= 8)
        return stirling_log(x, 0, &l);
    double xl = 0, pl, p = rising(&x, &xl, &pl), gl, g = stirling_log(x, xl, &gl);
    p = logarithm(p, pl, &pl);
    return plus(g, gl, -p, -pl, &l);
}

/* gamma(x) for x above 0, as (h + l) 2^k. */
static double gamma_parts(double x, double *lo, int *k) {
    double xl = 0, pl, p = rising(&x, &xl, &pl), gl, g = stirling_log(x, xl, &gl), l;
    double h = exponential(g, gl, &l, k);
    return over(h, l, p, pl, lo);
}

double tgamma(double x) {
    double l, h;
    int k;
    if (isnan(x) || x == HUGE_VAL)
        return x;
    if (x == 0)
        return too_large(negative(x));
    if (x < 0 && trunc(x) == x)
        return outside();
    if (fabs(x) < 0x1p-60) {
        h = 1 / x;
        if (magnitude(h) == INFINITE)
            errno = ERANGE;
        return h;
    }
    if (x > 172)
        return too_large(0);
    if (x > 0) {
        if (trunc(x) == x && x < 24) {
            /* A factorial, which is exact. */
            h = 1;
            for (double i = 2; i < x; i = i + 1)
                h *= i;
            return h;
        }
        h = gamma_parts(x, &l, &k);
        return scale(h, l, k);
    }
    double sl, s = sine_of_turns(x, &sl), a = -x;
    if (x < -190) {
        errno = ERANGE;
        return s < 0 ? -0.0 : 0;
    }
    /* 1 / (|x| gamma(|x|) sin(pi x) / pi) */
    h = gamma_parts(a, &l, &k);
    s = times(s, sl, a, 0, &sl);
    s = times(s, sl, h, l, &sl);
    h = over(1, 0, s, sl, &l);
    return scale(h, l, -k);
}

/* ----- the same for float and long double ----- */

/* v as a float; errno if it is out of the range of one. */
static float narrow(double v) {
    float f = (float)v;
    unsigned long m = magnitude(v);
    if (m < INFINITE && m != 0 && (magnitude(f) == INFINITE || magnitude(f) < 0x3810000000000000ul))
        errno = ERANGE;
    return f;
}

#define ONE(name)                                              \
    float name##f(float x) { return narrow(name(x)); }         \
    long double name##l(long double x) { return name(x); }
#define TWO(name)                                                        \
    float name##f(float x, float y) { return narrow(name(x, y)); }       \
    long double name##l(long double x, long double y) { return name(x, y); }
#define WHOLE(type, name)                        \
    type name##f(float x) { return name(x); }    \
    type name##l(long double x) { return name(x); }

ONE(acos) ONE(asin) ONE(atan) ONE(cos) ONE(sin) ONE(tan)
ONE(acosh) ONE(asinh) ONE(atanh) ONE(cosh) ONE(sinh) ONE(tanh)
ONE(exp) ONE(exp2) ONE(expm1) ONE(log) ONE(log10) ONE(log1p) ONE(log2) ONE(logb)
ONE(cbrt) ONE(fabs) ONE(sqrt) ONE(erf) ONE(erfc) ONE(lgamma) ONE(tgamma)
ONE(ceil) ONE(floor) ONE(nearbyint) ONE(rint) ONE(round) ONE(trunc)
TWO(atan2) TWO(hypot) TWO(pow) TWO(fmod) TWO(remainder) TWO(copysign)
TWO(fdim) TWO(fmax) TWO(fmin)
WHOLE(int, ilogb) WHOLE(long, lrint) WHOLE(long, lround)
WHOLE(long long, llrint) WHOLE(long long, llround)

long double nextafterl(long double x, long double y) { return nextafter(x, y); }
double nexttoward(double x, long double y) { return nextafter(x, y); }
long double nexttowardl(long double x, long double y) { return nextafter(x, y); }

float nexttowardf(float x, long double y) {
    if (isnan(x) || isnan(y))
        return NAN;
    double d = x;
    return d == y ? (float)y : nextafterf(x, d < y ? HUGE_VALF : -HUGE_VALF);
}

float nanf(const char *tag) { return (float)nan(tag); }
long double nanl(const char *tag) { return nan(tag); }
float frexpf(float x, int *e) { return (float)frexp(x, e); }
long double frexpl(long double x, int *e) { return frexp(x, e); }
float ldexpf(float x, int n) { return narrow(ldexp(x, n)); }
long double ldexpl(long double x, int n) { return ldexp(x, n); }
float scalbnf(float x, int n) { return narrow(ldexp(x, n)); }
long double scalbnl(long double x, int n) { return ldexp(x, n); }
float scalblnf(float x, long n) { return narrow(scalbln(x, n)); }
long double scalblnl(long double x, long n) { return scalbln(x, n); }
float remquof(float x, float y, int *q) { return (float)remquo(x, y, q); }
long double remquol(long double x, long double y, int *q) { return remquo(x, y, q); }
long double modfl(long double x, long double *w) { return modf(x, w); }

float modff(float x, float *w) {
    double d, f = modf(x, &d);
    *w = (float)d;
    return (float)f;
}

float fmaf(float x, float y, float z) {
    if ((fabs(x) == HUGE_VAL && y == 0) || (x == 0 && fabs(y) == HUGE_VAL))
        return (float)outside();
    /* The product is exact. If the sum is not, its last bit is made odd: a
       double has enough bits that the float is then rounded once. */
    double l, s = sum((double)x * y, z, &l);
    if (magnitude(s) < INFINITE && l != 0 && !(bits(s) & 1))
        s = real(negative(l) == negative(s) ? bits(s) + 1 : bits(s) - 1);
    if (isnan(s) && !isnan(x) && !isnan(y) && !isnan(z))
        return (float)outside();  /* infinity less infinity */
    return narrow(s);
}

long double fmal(long double x, long double y, long double z) { return fma(x, y, z); }
