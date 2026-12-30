/* scan.c: numbers and fields read from strings and streams (ADR-0073). */
#include <ctype.h>
#include <errno.h>
#include <limits.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <utf8.h>
#include <wctype.h>
#include "real.h"
#include "thread.h"
#include "wide.h"

/* The value of an octet as a digit, or 99. */
static int digit(int c) {
    if (c >= '0' && c <= '9')
        return c - '0';
    c = tolower(c);
    return c >= 'a' && c <= 'z' ? c - 'a' + 10 : 99;
}

/* Reads a number in base, or in the base that its prefix says for 0, as
   strtol does: *end is where it ends, or s if there is none; *neg whether a
   '-' came first; *over whether it is past ULONG_MAX, which it is then. */
static unsigned long number(const char *s, const char **end, int base, int *neg, int *over) {
    const char *p = s;
    while (isspace((unsigned char)*p))
        p++;
    *neg = *p == '-';
    *over = 0;
    *end = s;
    if (*p == '-' || *p == '+')
        p++;
    if ((base == 0 || base == 16) && p[0] == '0' && (p[1] == 'x' || p[1] == 'X')
        && digit((unsigned char)p[2]) < 16) {
        p += 2;
        base = 16;
    } else if (base == 0) {
        base = p[0] == '0' ? 8 : 10;
    }
    unsigned long most = ULONG_MAX / (unsigned long)base;
    unsigned long v = 0;
    for (;; p++) {
        int d = digit((unsigned char)*p);
        if (d >= base)
            return *over ? ULONG_MAX : v;
        *end = p + 1;
        unsigned long next = v * (unsigned long)base + (unsigned long)d;
        if (v > most || next < (unsigned long)d)
            *over = 1;
        v = next;
    }
}

long strtol(const char *s, char **end, int base) {
    const char *e;
    int neg, over;
    unsigned long v = number(s, &e, base, &neg, &over);
    if (end != NULL)
        *end = (char *)e;
    unsigned long most = neg ? (unsigned long)LONG_MAX + 1 : (unsigned long)LONG_MAX;
    if (over || v > most) {
        errno = ERANGE;
        return neg ? LONG_MIN : LONG_MAX;
    }
    return neg ? (long)(0 - v) : (long)v;
}

unsigned long strtoul(const char *s, char **end, int base) {
    const char *e;
    int neg, over;
    unsigned long v = number(s, &e, base, &neg, &over);
    if (end != NULL)
        *end = (char *)e;
    if (over) {
        errno = ERANGE;
        return ULONG_MAX;
    }
    return neg ? 0 - v : v;
}

/* The character at p, or, unless wide, the octet; returns its length. */
static int next(const char *p, int wide, int *c) {
    *c = (unsigned char)*p;
    return wide ? utf8_get(p, 4, c) : 1;
}

/* Whether c is in the set of a %[...], which begins at set and ends before
   end: octets, or characters if it is wide, ranges a-z, and '^' first for all
   others. */
static int in_set(int c, const char *set, const char *end, int wide) {
    int negate = *set == '^';
    if (negate)
        set++;
    for (const char *p = set; p < end;) {
        int lo, hi;
        p += next(p, wide, &lo);
        hi = lo;
        if (p + 1 < end && *p == '-')
            p += 1 + next(p + 1, wide, &hi);
        if (c >= lo && c <= hi)
            return !negate;
    }
    return negate;
}

/* Stores a number where its length says: -2 for hh, -1 for h, 0, or 1 for l. */
static void store(void *to, int length, unsigned long v) {
    if (length == -2)
        *(unsigned char *)to = (unsigned char)v;
    else if (length == -1)
        *(unsigned short *)to = (unsigned short)v;
    else if (length == 0)
        *(unsigned int *)to = (unsigned int)v;
    else
        *(unsigned long *)to = v;
}

/* What is read: octets or wide characters, from a string or a stream. Up to AHEAD of
   them were looked at and not taken. */
#define AHEAD 4
struct source {
    const char *s;
    const wchar_t *w;
    FILE *f;
    int wide;
    int ahead[AHEAD];
    int looked;
    long taken;
};

static int fetch(struct source *in) {
    if (in->f != NULL)
        return in->wide ? fgetwc(in->f) : getc_unlocked(in->f);
    if (in->wide)
        return *in->w == 0 ? EOF : *in->w++;
    return *in->s == 0 ? EOF : (unsigned char)*in->s++;
}

/* The one k after the next, or EOF. */
static int look(struct source *in, int k) {
    while (in->looked <= k) {
        if (in->looked > 0 && in->ahead[in->looked - 1] == EOF)
            return EOF;
        in->ahead[in->looked++] = fetch(in);
    }
    return in->ahead[k];
}

static void step(struct source *in, int k) {
    in->taken += k;
    in->looked -= k;
    for (int i = 0; i < in->looked; i++)
        in->ahead[i] = in->ahead[i + k];
}

/* The next character and how much of the source it is: 0 at the end. */
static int look_character(struct source *in, int *c) {
    *c = look(in, 0);
    if (*c == EOF)
        return 0;
    if (in->wide || *c < 0x80)
        return 1;
    char octets[AHEAD];
    int n = 0;
    int length = *c >= 0xf0 ? 4 : *c >= 0xe0 ? 3 : 2;
    while (n < length && look(in, n) != EOF) {
        octets[n] = (char)in->ahead[n];
        n++;
    }
    return utf8_get(octets, n, c);
}

static int is_space(struct source *in, int c) {
    return c != EOF && (in->wide ? iswspace(c) : isspace(c));
}

static void skip_space(struct source *in) {
    while (is_space(in, look(in, 0)))
        step(in, 1);
}

/* The octets of a number so far. */
struct part {
    char text[512];
    int n;
    int left;                     /* how much more the width allows */
};

static int next_of(struct source *in, struct part *p) {
    int c = p->left > 0 ? look(in, 0) : EOF;
    return c > 0 && c < 0x80 ? c : 0;
}

/* Takes the next octet; what does not fit is a digit that changes nothing, since the
   number is too large without it. */
static void take(struct source *in, struct part *p) {
    if (p->n < (int)sizeof p->text - 1)
        p->text[p->n++] = (char)look(in, 0);
    p->left--;
    step(in, 1);
}

static int take_one_of(struct source *in, struct part *p, const char *set) {
    int c = next_of(in, p);
    if (c == 0 || strchr(set, c) == NULL)
        return 0;
    take(in, p);
    return 1;
}

static int take_digits(struct source *in, struct part *p, int base) {
    int n = 0;
    for (int c = next_of(in, p); c != 0 && digit(c) < base; c = next_of(in, p)) {
        take(in, p);
        n++;
    }
    return n;
}

static int take_word(struct source *in, struct part *p, const char *word) {
    for (; *word != 0; word++) {
        if (tolower(next_of(in, p)) != *word)
            return 0;
        take(in, p);
    }
    return 1;
}

/* Reads an integer; 0 if there is none. */
static int integer(struct source *in, struct part *p, int base) {
    take_one_of(in, p, "+-");
    int zero = 0;
    if ((base == 0 || base == 16) && take_one_of(in, p, "0")) {
        zero = 1;
        if (take_one_of(in, p, "xX"))
            return take_digits(in, p, 16) > 0;
        if (base == 0)
            base = 8;
    }
    return take_digits(in, p, base == 0 ? 10 : base) > 0 || zero;
}

/* Reads a real number, as strtod knows them; 0 if there is none. */
static int real(struct source *in, struct part *p) {
    take_one_of(in, p, "+-");
    int c = tolower(next_of(in, p));
    if (c == 'i')
        return take_word(in, p, "inf") && (tolower(next_of(in, p)) != 'i' || take_word(in, p, "inity"));
    if (c == 'n') {
        if (!take_word(in, p, "nan"))
            return 0;
        if (!take_one_of(in, p, "("))
            return 1;
        while (isalnum(next_of(in, p)) || next_of(in, p) == '_')
            take(in, p);
        return take_one_of(in, p, ")");
    }
    int base = 10, n = 0;
    if (take_one_of(in, p, "0")) {
        if (take_one_of(in, p, "xX"))
            base = 16;
        else
            n = 1;
    }
    n += take_digits(in, p, base);
    if (take_one_of(in, p, "."))
        n += take_digits(in, p, base);
    if (n == 0)
        return 0;
    if (!take_one_of(in, p, base == 16 ? "pP" : "eE"))
        return 1;
    take_one_of(in, p, "+-");
    return take_digits(in, p, 10) > 0;
}

/* Where the characters of %c, %s and %[ go. */
struct text {
    char *to;                     /* NULL for none */
    char **made;                  /* %m: to is from malloc, and goes there */
    size_t n, size;
    int wide;                     /* as wide characters */
};

static int put_character(struct text *t, int c, int octet) {
    char s[4];
    int n = t->wide ? (int)sizeof(wchar_t) : octet ? 1 : utf8_put(s, c);
    if (octet)
        s[0] = (char)c;
    if (t->made != NULL && t->n + 8 > t->size) {
        char *more = realloc(t->to, 2 * t->size);
        if (more == NULL)
            return 0;
        t->to = more;
        t->size = 2 * t->size;
    }
    if (t->to == NULL)
        return 1;
    if (t->wide)
        *(wchar_t *)(t->to + t->n) = c;
    else
        memcpy(t->to + t->n, s, (size_t)n);
    t->n += (size_t)n;
    return 1;
}

/* The conversions d i u x X o p a e f g c s [ n and %, with '*', a width, m, and the
   lengths hh h l ll j z t and L; %lc %ls and %l[ make wide characters of what is read.
   The format is in UTF-8. */
static int scan(struct source *in, const char *fmt, va_list ap) {
    int done = 0;
    for (; *fmt; fmt++) {
        if (isspace((unsigned char)*fmt)) {
            skip_space(in);
            continue;
        }
        if (*fmt != '%' || fmt[1] == '%') {
            int want, length = 1;
            if (*fmt == '%') {
                fmt++;
                skip_space(in);
            }
            length = next(fmt, in->wide, &want);
            if (look(in, 0) == EOF)
                return done == 0 ? EOF : done;
            if (look(in, 0) != want)
                return done;
            step(in, 1);
            fmt += length - 1;
            continue;
        }
        fmt++;
        int skip = *fmt == '*';
        if (skip)
            fmt++;
        int width = 0;
        while (isdigit((unsigned char)*fmt)) {
            width = width * 10 + (*fmt - '0');
            fmt++;
        }
        int make = *fmt == 'm';
        if (make)
            fmt++;
        int length = 0;
        for (;; fmt++) {
            if (*fmt == 'h')
                length--;
            else if (*fmt == 'l' || *fmt == 'j' || *fmt == 'L')
                length = 1;
            else if (*fmt != 'z' && *fmt != 't')
                break;
        }
        char c = *fmt;
        if (c == 0)
            return done;
        if (c == 'C' || c == 'S') {
            c = c == 'C' ? 'c' : 's';
            length = 1;
        }
        if (c == 'n') {
            if (!skip)
                store(va_arg(ap, void *), length, (unsigned long)in->taken);
            continue;
        }
        if (c != 'c' && c != '[')
            skip_space(in);
        const char *set = fmt + 1, *set_end = set;
        if (c == '[') {
            if (*set_end == '^')
                set_end++;
            if (*set_end == ']')
                set_end++;
            while (*set_end != 0 && *set_end != ']')
                set_end++;
            if (*set_end == 0)
                return done;
            fmt = set_end;
        }
        if (look(in, 0) == EOF)
            return done == 0 ? EOF : done;
        if (c == 'c' || c == 's' || c == '[') {
            int most = width > 0 ? width : c == 'c' ? 1 : INT_MAX;
            int characters = in->wide || length > 0;
            struct text t = {NULL, NULL, 0, 0, length > 0};
            if (!skip && make) {
                t.made = va_arg(ap, char **);
                t.size = 60;
                t.to = malloc(t.size);
                if (t.to == NULL)
                    return done == 0 ? EOF : done;
            } else if (!skip) {
                t.to = va_arg(ap, char *);
            }
            int n = 0, fail = 0;
            for (; n < most; n++) {
                int v, units;
                if (characters)
                    units = look_character(in, &v);
                else
                    units = (v = look(in, 0)) != EOF;
                if (units == 0)
                    break;
                if (characters && v >= 0xdc80 && v <= 0xdcff) {
                    errno = EILSEQ;
                    fail = 1;
                    break;
                }
                if ((c == 's' && (characters ? iswspace(v) : isspace(v)))
                    || (c == '[' && !in_set(v, set, set_end, characters)))
                    break;
                if (!put_character(&t, v, !characters)) {
                    fail = 1;
                    break;
                }
                step(in, units);
            }
            if (fail || n == 0 || (c == 'c' && n < most)) {
                if (make)
                    free(t.to);
                return fail && done == 0 ? EOF : done;
            }
            if (c != 'c')
                put_character(&t, 0, 1);
            if (t.made != NULL)
                *t.made = t.to;
        } else {
            struct part p;
            p.n = 0;
            p.left = width > 0 ? width : INT_MAX;
            int is_real = strchr("aAeEfFgG", c) != NULL;
            int base = c == 'd' || c == 'u' ? 10 : c == 'x' || c == 'X' || c == 'p' ? 16
                     : c == 'o' ? 8 : c == 'i' ? 0 : -1;
            if (!is_real && base < 0)
                return done;
            if (!(is_real ? real(in, &p) : integer(in, &p, base)))
                return done;
            p.text[p.n] = 0;
            if (is_real) {
                double v = __parse_real(p.text, NULL, length > 0 ? 53 : 24);
                if (!skip && length > 0)
                    *va_arg(ap, double *) = v;
                else if (!skip)
                    *va_arg(ap, float *) = (float)v;
            } else {
                unsigned long v = c == 'd' || c == 'i' ? (unsigned long)strtol(p.text, NULL, base)
                                                       : strtoul(p.text, NULL, base);
                if (!skip)
                    store(va_arg(ap, void *), c == 'p' ? 0 : length, v);
            }
        }
        if (!skip)
            done++;
    }
    return done;
}

int vsscanf(const char *s, const char *fmt, va_list ap) {
    struct source in = {s};
    return scan(&in, fmt, ap);
}

/* What was looked at and not taken goes back. */
static int scan_stream(struct source *in, const char *fmt, va_list ap) {
    __hold_file(in->f);
    int r = scan(in, fmt, ap);
    while (in->looked > 0) {
        int c = in->ahead[--in->looked];
        if (c != EOF && in->wide)
            ungetwc(c, in->f);
        else if (c != EOF)
            ungetc(c, in->f);
    }
    if (r >= 0 && ferror(in->f) && r == 0)
        r = EOF;
    __release_file(in->f);
    return r;
}

int vfscanf(FILE *f, const char *fmt, va_list ap) {
    struct source in = {NULL, NULL, f};
    return scan_stream(&in, fmt, ap);
}

int __scan_wide(const wchar_t *s, FILE *f, const wchar_t *fmt, va_list ap) {
    size_t n = wcstombs(NULL, fmt, 0);
    char *format = n == (size_t)-1 ? NULL : malloc(n + 1);
    if (format == NULL)
        return EOF;
    wcstombs(format, fmt, n + 1);
    struct source in = {NULL, s, f, 1};
    int r = f != NULL ? scan_stream(&in, format, ap) : scan(&in, format, ap);
    free(format);
    return r;
}

int vscanf(const char *fmt, va_list ap) {
    return vfscanf(stdin, fmt, ap);
}

int sscanf(const char *s, const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vsscanf(s, fmt, ap);
    va_end(ap);
    return r;
}

int fscanf(FILE *f, const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vfscanf(f, fmt, ap);
    va_end(ap);
    return r;
}

int scanf(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vscanf(fmt, ap);
    va_end(ap);
    return r;
}
