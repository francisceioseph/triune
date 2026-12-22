/* tmath.c: ternary reals to and from text (ADR-0104). The root and the FMA are in
 * sys.s.
 *
 * Both directions are exact, as in real.c: a number is held in base 10^9 while
 * powers of 3 multiply or divide it. 1/3 has no end in decimal, so a division
 * stops at a limb chosen before the first one, and notes whether anything was
 * left. Dividing step by step and dropping the rest gives the same as dividing
 * once.
 */
#include <ctype.h>
#include <errno.h>
#include <string.h>
#include <tmath.h>
#include "real.h"

#define BASE ((__tword)1000000000)

/* The limb n[POINT - 1] counts ones; those before it are larger, and those from
   POINT on are the fraction. A __tdouble is below 10^2348, and the least one is
   above 10^-2369. */
#define POINT 265
#define LIMBS 800

#define MOST_DIGITS 2400

struct decimal {
    int from, to; /* those in use; the others are 0 */
    int last;     /* a division fills none from here on, */
    int more;     /* but says here that there would be */
    __tword n[LIMBS];
};

/* 3^k, for k up to 7: a limb times that fits a word. */
static const __tword small[] = {1, 3, 9, 27, 81, 243, 729, 2187};

/* d * 3^k + plus. */
static void multiply(struct decimal *d, int k, __tword plus) {
    __tword by = small[k];
    for (int i = d->to - 1; i >= d->from; i--) {
        __tword x = d->n[i] * by + plus;
        plus = x / BASE;
        d->n[i] = x - plus * BASE;
    }
    while (plus != 0) {
        __tword x = plus / BASE;
        d->n[--d->from] = plus - x * BASE;
        plus = x;
    }
    while (d->to > POINT && d->n[d->to - 1] == 0)
        d->to--;
}

/* d / 3^k. */
static void divide(struct decimal *d, int k) {
    __tword by = small[k], rest = 0;
    for (int i = d->from; i < d->to || rest != 0; i++) {
        if (i == d->to) {
            if (i >= d->last) {
                d->more = 1;
                break;
            }
            d->n[d->to++] = 0;
        }
        __tword x = rest * BASE + d->n[i];
        d->n[i] = x / by;
        rest = x - d->n[i] * by;
    }
    while (d->from < d->to && d->n[d->from] == 0)
        d->from++;
}

/* 3^(2^i). */
static const __tdouble powers[] = {
    0t1p1, 0t1p2, 0t1p4, 0t1p8, 0t1p16, 0t1p32, 0t1p64,
    0t1p128, 0t1p256, 0t1p512, 0t1p1024, 0t1p2048, 0t1p4096,
};
#define POWERS 13

/* x * 3^n. */
static __tdouble scaled(__tdouble x, int n) {
    int down = n < 0;
    for (n = down ? -n : n; n >= 8192; n -= 4096)
        x = down ? x / powers[12] : x * powers[12];
    for (int i = 0; n > 0; i++, n >>= 1)
        if (n & 1)
            x = down ? x / powers[i] : x * powers[i];
    return x;
}

/* The least integer above 3^45 / 2: from here on a number is a whole one. */
#define WHOLE ((0t1p45 + 1) / 2)

/* x > 0 as a whole number of 46 trits times 3^*place. */
static __tdouble whole(__tdouble x, int *place) {
    int n = 0, small = x < WHOLE;
    for (int i = POWERS - 1; i >= 0; i--) {
        if (small && x * powers[i] < WHOLE) {
            x = x * powers[i];
            n -= 1 << i;
        } else if (!small && x / powers[i] >= WHOLE) {
            x = x / powers[i];
            n += 1 << i;
        }
    }
    if (small) {
        x = x * 3;
        n--;
    }
    *place = n;
    return x;
}

/* The first `want` decimal digits of x > 0, and then some, of which *point are
   before the decimal point. They end in one that is not 0 if more follow. */
static int first_digits(__tdouble x, char *digits, int want, int *point) {
    struct decimal d;
    int place;
    x = whole(x, &place);
    __tword upper = (__tword)(x / 0t1p23);
    d.from = d.to = POINT;
    multiply(&d, 0, upper);
    multiply(&d, 7, 0);
    multiply(&d, 7, 0);
    multiply(&d, 7, 0);
    multiply(&d, 2, (__tword)(x - upper * 0t1p23));
    /* The first digit is near 10^(place + 45) log10(3). */
    int first = (place + 45) * 4771 / 10000;
    d.last = POINT + 2 + (first < want + 12 ? (want + 12 - first) / 9 : 0);
    d.more = 0;
    for (int k = place; k > 0; k -= 7)
        multiply(&d, k < 7 ? k : 7, 0);
    for (int k = -place; k > 0; k -= 7)
        divide(&d, k < 7 ? k : 7);

    int n = 0, zeros = 0;
    for (int i = d.from; i < d.to; i++) {
        if (n > want + 9) {
            d.more |= d.n[i] != 0;
            continue;
        }
        int v = (int)d.n[i];
        for (int j = 8; j >= 0; j--) {
            digits[n + j] = (char)('0' + v % 10);
            v /= 10;
        }
        n += 9;
    }
    while (digits[zeros] == '0')
        zeros++;
    *point = (POINT - d.from) * 9 - zeros;
    n -= zeros;
    memmove(digits, digits + zeros, (size_t)n);
    if (d.more)
        digits[n++] = '1';
    while (digits[n - 1] == '0')
        n--;
    return n;
}

/* The fraction of d against 1/2: -1, 0 or 1. */
static int half(const struct decimal *d) {
    __tword first = d->from <= POINT && d->to > POINT ? d->n[POINT] : 0;
    if (first != BASE / 2)
        return first < BASE / 2 ? -1 : 1;
    if (d->more)
        return 1;
    for (int i = POINT + 1; i < d->to; i++)
        if (d->n[i] != 0)
            return 1;
    return 0;
}

/* Whether a number has more than n trits before its point: it is above 3^n / 2,
   for its whole part v and the fraction of d. */
static int above(const struct decimal *d, __tdouble v, int n) {
    __tdouble most = (scaled(1, n) - 1) / 2;
    return v > most || (v == most && half(d) > 0);
}

/* d > 0 cut to `trits` trits, but none below 3^least. */
static __tdouble cut(struct decimal *d, int trits, int least) {
    __tdouble v, far = scaled(1, trits + 7), near = scaled(1, trits - 8);
    int place = 0;
    d->last = d->to > POINT ? d->to : POINT + 1;
    d->more = 0;
    for (;;) {
        v = 0;
        if (d->from < POINT - 3)
            v = far;
        else
            for (int i = d->from; i < POINT; i++)
                v = v * 1000000000 + d->n[i];
        if (v >= far) {
            divide(d, 7);
            place += 7;
        } else if (above(d, v, trits)) {
            divide(d, 1);
            place++;
        } else if (place - 7 >= least && v < near) {
            multiply(d, 7, 0);
            place -= 7;
        } else if (place > least && !above(d, v, trits - 1)) {
            multiply(d, 1, 0);
            place--;
        } else {
            break;
        }
    }
    return scaled(half(d) > 0 ? v + 1 : v, place);
}

/* The value of n digits at s, which may have a point among them. The first is not
   0, and `point` of them count whole ones. */
static __tdouble value(const char *s, int n, int point, int trits) {
    if (point > 2360)
        return TINFINITY;
    if (point < -2370)
        return 0;
    struct decimal d;
    /* Where the first digit is: its limb, and its place there. */
    int at = POINT - 1 - (point + 2690) / 9 + 299, place = (point + 2690) % 9;
    __tword x = 0;
    d.from = at < POINT ? at : POINT;
    for (int i = POINT; i < at; i++)
        d.n[i] = 0;
    for (int i = 0; i < n; s++) {
        if (*s == '.')
            continue;
        i++;
        x = x * 10 + (*s - '0');
        if (i == n)
            for (; place > 0; place--)
                x = x * 10;
        if (place-- > 0)
            continue;
        d.n[at++] = x;
        x = 0;
        place = 8;
        if (at == LIMBS - 1 && i < n) {
            /* The rest counts as more than 0: the last digit is not 0. */
            d.n[at++] = 1;
            break;
        }
    }
    while (at < POINT)
        d.n[at++] = 0;
    d.to = at;
    while (d.from < d.to && d.n[d.from] == 0)
        d.from++;
    /* A __tfloat has its last trit at 3^-202, and a __tdouble at 3^-4965. */
    return cut(&d, trits, trits == 46 ? -4965 : -202);
}

/* ----- writing ----- */

struct out {
    char *s;
    size_t n;
    int len;
};

static void put(struct out *o, char c) {
    if ((size_t)o->len + 1 < o->n)
        o->s[o->len] = c;
    o->len++;
}

static void put_all(struct out *o, const char *s) {
    while (*s != 0)
        put(o, *s++);
}

static int ended(struct out *o) {
    if (o->n > 0)
        o->s[(size_t)o->len < o->n ? (size_t)o->len : o->n - 1] = 0;
    return o->len;
}

/* n digits, the first `point` of them before the point: with an exponent after
   `mark` if they stand far from it, or need more than `most` places. */
static void put_digits(struct out *o, const char *digits, int n, int point, int most, char mark) {
    int e = point - 1, power = e < -4 || e >= most;
    if (power)
        point = 1;
    if (point <= 0)
        put(o, '0');
    for (int i = 0; i < n || i < point; i++) {
        if (i == 0 && point <= 0) {
            put(o, '.');
            for (int j = point; j < 0; j++)
                put(o, '0');
        } else if (i == point) {
            put(o, '.');
        }
        put(o, i < n ? digits[i] : '0');
    }
    if (!power)
        return;
    put(o, mark);
    if (e < 0 || mark == 'e')
        put(o, e < 0 ? '-' : '+');
    if (e < 0)
        e = -e;
    for (int unit = 1000; unit > 0; unit /= 10)
        if (e >= unit || unit == 1 || (unit == 10 && mark == 'e'))
            put(o, (char)('0' + e / unit % 10));
}

/* The sign of x, and all of it if it has no digits: returns whether it has. */
static int put_sign(struct out *o, __tdouble x) {
    if (x < 0)
        put(o, '-');
    if (x == 0)
        put(o, '0');
    else if (x != x)
        put_all(o, "nan");
    else if (x == TINFINITY || -x == TINFINITY)
        put_all(o, "inf");
    else
        return 1;
    return 0;
}

static int write_real(char *s, size_t n, int want, __tdouble x, int trits) {
    struct out o = {s, n, 0};
    if (!put_sign(&o, x))
        return ended(&o);
    if (x < 0)
        x = -x;
    char all[MOST_DIGITS + 30], some[TDBL_DECIMAL_DIG + 1];
    int point, count, most = want;
    if (want > 0) {
        if (want > MOST_DIGITS)
            want = MOST_DIGITS;
        count = __round_digits(all, first_digits(x, all, want, &point), &point, want);
    } else {
        /* If some digits give the number back, more do too: a number is nearest
           to all that lies within the same distance on either side. */
        most = trits == 46 ? TDBL_DECIMAL_DIG : TFLT_DECIMAL_DIG;
        int have = first_digits(x, all, most, &point), first = point;
        int low = 1, high = most;
        while (low < high) {
            int middle = (low + high) / 2, p = first;
            int k = have < middle + 1 ? have : middle + 1;
            memcpy(some, all, (size_t)k);
            /* After the digit that decides there is something, or nothing. */
            if (have > k)
                some[k++] = '1';
            k = __round_digits(some, k, &p, middle);
            if (value(some, k, p, trits) == x)
                high = middle;
            else
                low = middle + 1;
        }
        count = __round_digits(all, have, &point, low);
    }
    put_digits(&o, all, count, point, most, 'e');
    return ended(&o);
}

int strfromtd(char *s, size_t n, int digits, __tdouble x) {
    return write_real(s, n, digits, x, 46);
}

int strfromtf(char *s, size_t n, int digits, __tfloat x) {
    return write_real(s, n, digits, x, 22);
}

int strtrits(char *s, size_t n, __tdouble x) {
    struct out o = {s, n, 0};
    if (x < 0 || x == 0 || x != x || x == TINFINITY) {
        /* The sign of a number is in its trits. */
        if (!(x < 0) || -x == TINFINITY) {
            if (x == 0)
                put_all(&o, "0t");
            put_sign(&o, x);
            return ended(&o);
        }
    }
    int place, minus = x < 0;
    x = whole(minus ? -x : x, &place);
    __tword upper = (__tword)(x / 0t1p23), lower = (__tword)(x - upper * 0t1p23);
    char trits[50];
    int i = 48, end;
    for (int k = 0; k < 48; k++) {
        /* A rest of 2 is a T and one more above. */
        __tword t = lower % 3;
        lower = lower / 3;
        if (k == 22)
            lower = lower + upper;
        if (t == 2) {
            t = -1;
            lower = lower + 1;
        }
        if (minus)
            t = -t;
        trits[--i] = t == 0 ? '0' : t > 0 ? '1' : 'T';
    }
    while (trits[i] == '0')
        i++;
    for (end = 48; trits[end - 1] == '0'; end--)
        ;
    put_all(&o, "0t");
    put_digits(&o, trits + i, end - i, 48 - i + place, 46, 'p');
    return ended(&o);
}

/* ----- reading ----- */

/* Whether s begins with the letters of `word`, of any case. */
static int begins(const char *s, const char *word) {
    while (*word != 0)
        if (tolower((unsigned char)*s++) != *word++)
            return 0;
    return 1;
}

/* The exponent after the letter at s; *end is then after it. */
static int exponent(const char *s, const char **end) {
    const char *p = s + 1;
    int minus = *p == '-', v = 0;
    if (*p == '-' || *p == '+')
        p++;
    if (!isdigit((unsigned char)*p))
        return 0;
    for (; isdigit((unsigned char)*p); p++)
        if (v < 100000000)
            v = v * 10 + (*p - '0');
    *end = p;
    return minus ? -v : v;
}

/* A number in trits, after its 0t; *end stays as it is if there is none. */
static __tdouble read_trits(const char *s, const char **end, int *is_zero) {
    __tdouble x = 0;
    int place = 0, after = 0, any = 0, kept = 0;
    for (;; s++) {
        if (*s == '.' && !after) {
            after = 1;
            continue;
        }
        if (*s != '0' && *s != '1' && *s != 'T')
            break;
        any = 1;
        /* Trits that no number holds are cut here already. */
        if (kept < 46) {
            x = x * 3 + (*s == 'T' ? -1 : *s - '0');
            kept += x != 0;
            place -= after;
        } else {
            place += !after;
        }
    }
    if (!any)
        return 0;
    *end = s;
    *is_zero = x == 0;
    if (*s == 'p' || *s == 'P')
        place += exponent(s, end);
    if (place > 5000)
        place = 5000;
    if (place < -5100)
        place = -5100;
    return scaled(x, place);
}

/* A number in decimal; *end stays as it is if there is none. */
static __tdouble read_digits(const char *s, const char **end, int trits, int *is_zero) {
    const char *first = s, *p = s;
    int n = 0, last = 0, point = 0, after = 0, any = 0;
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
        if (n++ == 0)
            first = p;
        point += !after;
        if (*p != '0')
            last = n;
    }
    if (!any)
        return 0;
    *end = p;
    *is_zero = n == 0;
    if (*p == 'e' || *p == 'E')
        point += exponent(p, end);
    return n == 0 ? 0 : value(first, last, point, trits);
}

static __tdouble read_real(const char *s, char **end, int trits) {
    const char *p = s, *stop = s;
    while (isspace((unsigned char)*p))
        p++;
    int minus = *p == '-', is_zero = 0;
    if (*p == '-' || *p == '+')
        p++;
    __tdouble v = 0;
    if (begins(p, "inf")) {
        stop = p + (begins(p, "infinity") ? 8 : 3);
        v = TINFINITY;
    } else if (begins(p, "nan")) {
        stop = p + 3;
        v = TNAN;
    } else {
        if (p[0] == '0' && p[1] == 't')
            v = read_trits(p + 2, &stop, &is_zero);
        if (stop == s)
            v = read_digits(p, &stop, trits, &is_zero);
        if (trits == 22)
            v = (__tfloat)v;
        if (stop != s && (v == TINFINITY || -v == TINFINITY || (v == 0 && !is_zero)))
            errno = ERANGE;
    }
    if (end != NULL)
        *end = (char *)stop;
    return minus ? -v : v;
}

__tdouble strtotd(const char *s, char **end) {
    return read_real(s, end, 46);
}

__tfloat strtotf(const char *s, char **end) {
    return (__tfloat)read_real(s, end, 22);
}

int tisnan(__tdouble x) {
    return x != x;
}
