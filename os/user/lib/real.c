/* real.c: floating point to and from decimal digits (ADR-0095).
 *
 * Both directions are exact: a double is a whole number times a power of
 * two, so it has finitely many decimal digits, and all are there before
 * anything is rounded. A number is held in base 10^9 while powers of two
 * multiply or divide it. That is the plain way and not the fastest one, but
 * a number near 1 needs only a few steps.
 */
#include <ctype.h>
#include <errno.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include "real.h"

#define BASE 1000000000

/* The limb n[POINT - 1] counts ones; those before it are larger, and those
   from POINT on are the fraction. A double has up to 309 digits before the
   point and 1074 after it. */
#define POINT 40
#define LIMBS 176

struct decimal {
    unsigned n[LIMBS];
    int from, to; /* those in use; the others are 0 */
};

static void trim(struct decimal *d) {
    while (d->from < d->to && d->n[d->from] == 0)
        d->from++;
    while (d->to > d->from && d->n[d->to - 1] == 0)
        d->to--;
}

/* d times 2^k, for k up to 11: a limb times 2^11 fits a word. */
static void multiply(struct decimal *d, int k) {
    __tword by = 1 << k, carry = 0;
    for (int i = d->to - 1; i >= d->from; i--) {
        __tword x = d->n[i] * by + carry;
        carry = x / BASE;
        d->n[i] = (unsigned)(x - carry * BASE);
    }
    if (carry != 0)
        d->n[--d->from] = (unsigned)carry;
    trim(d);
}

/* d divided by 2^k, for k up to 9: 2^9 divides 10^9, so one more limb holds
   what is left. If there is no room, the last limb says that there is more,
   which is all that rounding asks. */
static void divide(struct decimal *d, int k) {
    __tword by = 1 << k, rest = 0;
    for (int i = d->from; i < d->to; i++) {
        __tword x = rest * BASE + d->n[i];
        __tword q = x / by;
        d->n[i] = (unsigned)q;
        rest = x - q * by;
    }
    if (rest != 0) {
        if (d->to == LIMBS)
            d->n[LIMBS - 1] |= 1;
        else
            d->n[d->to++] = (unsigned)(rest * (BASE / by));
    }
    trim(d);
}

int __digits(double v, char *digits, int *point) {
    union real r;
    r.d = v;
    *point = 0;
    if (r.u == 0)
        return 0;
    int e = (int)(r.u >> 52);
    unsigned long m = r.u & 0xffffffffffffful;
    if (e == 0)
        e = 1;
    else
        m |= 1ul << 52;
    e -= 1075;
    while ((m & 0xff) == 0) {
        m >>= 8;
        e += 8;
    }
    while ((m & 1) == 0) {
        m >>= 1;
        e++;
    }
    struct decimal d;
    d.from = POINT - 2;
    d.to = POINT;
    d.n[POINT - 2] = (unsigned)(m / BASE);
    d.n[POINT - 1] = (unsigned)(m % BASE);
    trim(&d);
    int down = -e;
    for (; e > 0; e -= 11)
        multiply(&d, e < 11 ? e : 11);
    for (; down > 0; down -= 9)
        divide(&d, down < 9 ? down : 9);

    int n = 0;
    for (int i = d.from; i < d.to; i++) {
        int x = (int)d.n[i];
        for (int j = 8; j >= 0; j--) {
            digits[n + j] = (char)('0' + x % 10);
            x /= 10;
        }
        n += 9;
    }
    int zeros = 0;
    while (digits[zeros] == '0')
        zeros++;
    while (digits[n - 1] == '0')
        n--;
    memmove(digits, digits + zeros, (size_t)(n - zeros));
    *point = (POINT - d.from) * 9 - zeros;
    return n - zeros;
}

int __round_digits(char *digits, int n, int *point, int keep) {
    if (keep >= n)
        return n;
    if (keep < 0)
        return 0;
    int up = digits[keep] > '5'
        || (digits[keep] == '5' && (keep + 1 < n || (keep > 0 && (digits[keep - 1] & 1))));
    n = keep;
    if (up) {
        while (n > 0 && digits[n - 1] == '9')
            n--;
        if (n == 0) {
            digits[0] = '1';
            ++*point;
            return 1;
        }
        digits[n - 1]++;
    }
    while (n > 0 && digits[n - 1] == '0')
        n--;
    return n;
}

double __nearest(unsigned long m, int e, int bits) {
    union real r;
    r.u = 0;
    if (m == 0)
        return 0;
    for (int k = 32; k > 0; k /= 2)
        if (m >> (64 - k) == 0) {
            m <<= k;
            e -= k;
        }
    /* m is now worth 1 to 2, times 2^e. */
    e += 63;
    int least = bits == 53 ? -1022 : -126;
    if (e > -least + 1) {
        errno = ERANGE;
        return HUGE_VAL;
    }
    int drop = 64 - bits, small = e < least;
    if (small) {
        drop += least - e;
        e = least;
    }
    unsigned long rest, half;
    if (drop > 64) {
        r.u = 0;
        rest = 1;
        half = 2;
    } else {
        half = 1ul << (drop - 1);
        r.u = drop == 64 ? 0 : m >> drop;
        rest = drop == 64 ? m : m & (half * 2 - 1);
    }
    if (rest > half || (rest == half && (r.u & 1)))
        r.u++;
    if (small && rest != 0)
        errno = ERANGE;
    /* r.u units of 2^(e - bits + 1): exact as a double. */
    if (bits == 24) {
        double unit;
        union real p;
        p.u = (unsigned long)(e - 23 + 1023) << 52;
        unit = p.d;
        double v = (double)r.u * unit;
        if (v > 3.4028234663852886e38) {
            errno = ERANGE;
            return HUGE_VAL;
        }
        return v;
    }
    /* The first bit of a normal number adds 1 to the exponent. */
    r.u += (unsigned long)(e + 1022) << 52;
    if (r.u == 0x7ff0000000000000ul)
        errno = ERANGE;
    return r.d;
}

/* Whether s begins with the letters of `word`, of any case. */
static int begins(const char *s, const char *word) {
    while (*word != 0)
        if (tolower((unsigned char)*s++) != *word++)
            return 0;
    return 1;
}

/* The exponent after an 'e' or a 'p' at s, or 0 if there is none; *end is
   then after it. */
static int exponent(const char *s, const char **end) {
    const char *p = s + 1;
    int neg = *p == '-', v = 0;
    if (*p == '-' || *p == '+')
        p++;
    if (!isdigit((unsigned char)*p))
        return 0;
    for (; isdigit((unsigned char)*p); p++)
        if (v < 100000)
            v = v * 10 + (*p - '0');
    *end = p;
    return neg ? -v : v;
}

static int hex_digit(int c) {
    return isdigit(c) ? c - '0' : isxdigit(c) ? tolower(c) - 'a' + 10 : -1;
}

/* A hexadecimal number after its 0x, or *end as it was. */
static double hexadecimal(const char *s, const char **end, int bits) {
    unsigned long m = 0;
    int e = 0, any = 0, after = 0;
    for (;; s++) {
        int d = hex_digit((unsigned char)*s);
        if (*s == '.' && !after) {
            after = 1;
            continue;
        }
        if (d < 0)
            break;
        any = 1;
        if (m >> 60 == 0) {
            m = m << 4 | (unsigned long)d;
            e -= after ? 4 : 0;
        } else {
            m |= d != 0;
            e += after ? 0 : 4;
        }
    }
    if (!any)
        return 0;
    *end = s;
    if (*s == 'p' || *s == 'P')
        e += exponent(s, end);
    return __nearest(m, e, bits);
}

static const double tens[] = {
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11,
    1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
};

/* The value of n digits, of which the first is not 0 and the first `point`
   come before the decimal point; `more` says that others not 0 follow. */
static double value(const char *digits, int n, int point, int more, int bits) {
    if (point > 310)
        return __nearest(1, 5000, bits);
    if (point < -330)
        return __nearest(1, -5000, bits);
    if (n <= 15 && bits == 53 && !more) {
        /* The digits and the power of ten are exact: one rounding. */
        unsigned long m = 0;
        for (int i = 0; i < n; i++)
            m = m * 10 + (unsigned long)(digits[i] - '0');
        int e = point - n;
        if (e >= 0 && e <= 22)
            return (double)m * tens[e];
        if (e < 0 && e >= -22)
            return (double)m / tens[-e];
    }
    struct decimal d;
    /* The limb that holds the first digit, and its place in it. */
    int at = point > 0 ? POINT - 1 - (point - 1) / 9 : POINT + -point / 9;
    int place = point > 0 ? (point - 1) % 9 : 8 - -point % 9;
    d.from = at;
    unsigned x = 0;
    for (int i = 0; i < n; i++) {
        x = x * 10 + (unsigned)(digits[i] - '0');
        if (place-- == 0) {
            d.n[at++] = x;
            x = 0;
            place = 8;
        }
    }
    if (place != 8) {
        while (place-- >= 0)
            x *= 10;
        d.n[at++] = x;
    }
    if (more)
        d.n[at++] = 1;
    while (at < POINT)
        d.n[at++] = 0;
    d.to = at;
    trim(&d);
    /* A whole number of 56 bits at least, and a fraction. */
    int e = 0;
    while (d.from < POINT - 3) {
        divide(&d, 9);
        e += 9;
    }
    while (d.from == POINT - 3 && d.n[POINT - 3] >= 18) {
        int k = d.n[POINT - 3] >= 18 * 512 ? 9 : d.n[POINT - 3] >= 18 * 16 ? 4 : 1;
        divide(&d, k);
        e += k;
    }
    while (d.from >= POINT) {
        multiply(&d, 11);
        e -= 11;
    }
    unsigned long m;
    for (;;) {
        m = 0;
        for (int i = d.from; i < POINT; i++)
            m = m * BASE + (i < d.to ? d.n[i] : 0);
        if (m >> 55 != 0)
            break;
        multiply(&d, 8);
        e -= 8;
    }
    if (d.to > POINT)
        m |= 1;
    return __nearest(m, e, bits);
}

/* More digits than decide between two doubles: 767 can. */
#define MOST 780

double __parse_real(const char *s, char **end, int bits) {
    const char *p = s, *stop = s;
    while (isspace((unsigned char)*p))
        p++;
    int neg = *p == '-';
    if (*p == '-' || *p == '+')
        p++;
    double v = 0;
    if (begins(p, "inf")) {
        stop = p + (begins(p, "infinity") ? 8 : 3);
        v = HUGE_VAL;
    } else if (begins(p, "nan")) {
        stop = p + 3;
        v = NAN;
        if (*stop == '(') {
            const char *q = stop + 1;
            while (isalnum((unsigned char)*q) || *q == '_')
                q++;
            if (*q == ')')
                stop = q + 1;
        }
    } else {
        if (p[0] == '0' && (p[1] == 'x' || p[1] == 'X'))
            v = hexadecimal(p + 2, &stop, bits);
        if (stop == s) {
            char digits[MOST];
            int n = 0, point = 0, after = 0, more = 0, any = 0;
            for (;; p++) {
                if (*p == '.' && !after) {
                    after = 1;
                    continue;
                }
                if (!isdigit((unsigned char)*p))
                    break;
                any = 1;
                if (n == 0 && *p == '0') {
                    point -= after;
                    continue;
                }
                point += !after;
                if (n < MOST)
                    digits[n++] = *p;
                else
                    more |= *p != '0';
            }
            if (any) {
                stop = p;
                if (*p == 'e' || *p == 'E')
                    point += exponent(p, &stop);
                while (n > 0 && digits[n - 1] == '0' && !more)
                    n--;
                if (n > 0)
                    v = value(digits, n, point, more, bits);
            }
        }
    }
    if (end != NULL)
        *end = (char *)stop;
    return neg ? -v : v;
}

double strtod(const char *s, char **end) {
    return __parse_real(s, end, 53);
}

long double strtold(const char *s, char **end) {
    return __parse_real(s, end, 53);
}

float strtof(const char *s, char **end) {
    return (float)__parse_real(s, end, 24);
}

double atof(const char *s) {
    return __parse_real(s, NULL, 53);
}
