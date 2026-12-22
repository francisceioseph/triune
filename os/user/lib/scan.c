/* scan.c: numbers and fields read from strings (ADR-0073). */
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

/* The conversions d i u x X o a e f g c s [ n and %, with '*', a width, and the
   lengths hh h l ll j z t and L; %lc %ls and %l[ read UTF-8 as wide
   characters. */
int vsscanf(const char *s, const char *fmt, va_list ap) {
    const char *start = s;
    int done = 0;
    for (; *fmt; fmt++) {
        if (isspace((unsigned char)*fmt)) {
            while (isspace((unsigned char)*s))
                s++;
            continue;
        }
        if (*fmt != '%') {
            if (*s != *fmt)
                return *s == 0 && done == 0 ? EOF : done;
            s++;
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
        if (c == 'n') {
            if (!skip)
                store(va_arg(ap, void *), length, (unsigned long)(s - start));
            continue;
        }
        if (c != 'c' && c != '[')
            while (isspace((unsigned char)*s))
                s++;
        if (c == '%') {
            if (*s != '%')
                return *s == 0 && done == 0 ? EOF : done;
            s++;
            continue;
        }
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
        if (*s == 0)
            return done == 0 ? EOF : done;
        if ((c == 'c' || c == 's' || c == '[') && length > 0) {
            int most = width > 0 ? width : c == 'c' ? 1 : INT_MAX;
            wchar_t *to = skip ? NULL : va_arg(ap, wchar_t *);
            int n = 0;
            for (; n < most && *s != 0; n++) {
                int w, octets = next(s, 1, &w);
                if (w >= 0xdc80 && w <= 0xdcff) {
                    errno = EILSEQ;
                    return done == 0 ? EOF : done;
                }
                if ((c == 's' && iswspace(w)) || (c == '[' && !in_set(w, set, set_end, 1)))
                    break;
                if (to != NULL)
                    to[n] = w;
                s += octets;
            }
            if (n == 0 || (c == 'c' && n < most))
                return done;
            if (to != NULL && c != 'c')
                to[n] = 0;
        } else if (c == 'c' || c == 's' || c == '[') {
            int most = width > 0 ? width : c == 'c' ? 1 : INT_MAX;
            char *to = skip ? NULL : va_arg(ap, char *);
            int n = 0;
            while (n < most && s[n] != 0
                   && (c == 'c' || (c == 's' && !isspace((unsigned char)s[n]))
                       || (c == '[' && in_set((unsigned char)s[n], set, set_end, 0)))) {
                if (to != NULL)
                    to[n] = s[n];
                n++;
            }
            if (n == 0 || (c == 'c' && n < most))
                return done;
            if (to != NULL && c != 'c')
                to[n] = 0;
            s += n;
        } else if (strchr("aAeEfFgG", c) != NULL) {
            /* At most width octets of s: a copy only if there is a width. */
            char *part = NULL, *end;
            if (width > 0) {
                part = strndup(s, (size_t)width);
                if (part == NULL)
                    return done;
            }
            const char *from = part != NULL ? part : s;
            double v = __parse_real(from, &end, length > 0 ? 53 : 24);
            int n = (int)(end - from);
            free(part);
            if (n == 0)
                return done;
            if (!skip) {
                if (length > 0)
                    *va_arg(ap, double *) = v;
                else
                    *va_arg(ap, float *) = (float)v;
            }
            s += n;
        } else {
            int base = c == 'd' || c == 'u' ? 10 : c == 'x' || c == 'X' ? 16 : c == 'o' ? 8 : c == 'i' ? 0 : -1;
            if (base < 0)
                return done;
            /* At most width octets of s. */
            char part[80];
            int most = width > 0 && width < (int)sizeof part ? width : (int)sizeof part - 1;
            int n = 0;
            while (n < most && s[n] != 0) {
                part[n] = s[n];
                n++;
            }
            part[n] = 0;
            char *end;
            unsigned long v = c == 'd' || c == 'i' ? (unsigned long)strtol(part, &end, base)
                                                   : strtoul(part, &end, base);
            if (end == part)
                return done;
            if (!skip)
                store(va_arg(ap, void *), length, v);
            s += end - part;
        }
        if (!skip)
            done++;
    }
    return done;
}

int sscanf(const char *s, const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vsscanf(s, fmt, ap);
    va_end(ap);
    return r;
}
