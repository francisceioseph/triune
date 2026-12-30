/* wchar.c: wide characters, and UTF-8 (ADR-0096). */
#include <errno.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <utf8.h>
#include <wchar.h>
#include <wctype.h>
#include "thread.h"
#include "wide.h"

/* ---- One character ---- */

/* How many octets a character that begins with c has, or 0. */
static int length_of(int c) {
    return c < 0x80 ? 1 : c < 0xc2 || c > 0xf4 ? 0 : c < 0xe0 ? 2 : c < 0xf0 ? 3 : 4;
}

/* Whether the n octets at s, fewer than they should be, may begin a character:
   whether the least that may follow makes one. */
static int may_begin(const char *s, int n) {
    int first = (unsigned char)s[0];
    char all[4];
    memcpy(all, s, (size_t)n);
    if (n == 1)
        all[1] = (char)(first == 0xe0 ? 0xa0 : first == 0xf0 ? 0x90 : 0x80);
    for (int i = n < 2 ? 2 : n; i < 4; i++)
        all[i] = (char)0x80;
    int c, length = length_of(first);
    return length > n && utf8_get(all, length, &c) == length;
}

size_t mbrtowc(wchar_t *to, const char *s, size_t n, mbstate_t *state) {
    static mbstate_t own;
    if (state == NULL)
        state = &own;
    if (s == NULL) {
        to = NULL;
        s = "";
        n = 1;
    }
    if (n == 0)
        return (size_t)-2;
    char all[4];
    int had = state->__n;
    memcpy(all, state->__s, (size_t)had);
    int more = n < (size_t)(4 - had) ? (int)n : 4 - had;
    memcpy(all + had, s, (size_t)more);
    int c, length = utf8_get(all, had + more, &c);
    if (c >= 0xdc80 && c <= 0xdcff) {
        if (had + more < 4 && may_begin(all, had + more)) {
            state->__n = (unsigned char)(had + more);
            memcpy(state->__s, all, (size_t)(had + more));
            return (size_t)-2;
        }
        state->__n = 0;
        errno = EILSEQ;
        return (size_t)-1;
    }
    state->__n = 0;
    if (to != NULL)
        *to = c;
    return c == 0 ? 0 : (size_t)(length - had);
}

size_t mbrlen(const char *s, size_t n, mbstate_t *state) {
    static mbstate_t own;
    return mbrtowc(NULL, s, n, state != NULL ? state : &own);
}

int mbsinit(const mbstate_t *state) {
    return state == NULL || state->__n == 0;
}

size_t wcrtomb(char *s, wchar_t c, mbstate_t *state) {
    if (state != NULL)
        state->__n = 0;
    if (s == NULL)
        return 1;
    if (c < 0 || c > 0x10ffff || (c >= 0xd800 && c <= 0xdfff)) {
        errno = EILSEQ;
        return (size_t)-1;
    }
    return (size_t)utf8_put(s, c);
}

wint_t btowc(int c) {
    return c >= 0 && c < 128 ? c : WEOF;
}

int wctob(wint_t c) {
    return c >= 0 && c < 128 ? c : EOF;
}

/* ---- Strings of them ---- */

size_t mbsnrtowcs(wchar_t *to, const char **from, size_t octets, size_t n, mbstate_t *state) {
    static mbstate_t own;
    if (state == NULL)
        state = &own;
    const char *s = *from;
    size_t done = 0;
    while (to == NULL || done < n) {
        wchar_t c;
        size_t length = octets == 0 ? (size_t)-2 : mbrtowc(&c, s, octets, state);
        if (length == (size_t)-1) {
            if (to != NULL)
                *from = s;
            return length;
        }
        if (length == (size_t)-2) {
            s += octets;
            break;
        }
        if (to != NULL)
            to[done] = c;
        if (length == 0) {
            if (to != NULL)
                *from = NULL;
            return done;
        }
        done++;
        s += length;
        octets -= length;
    }
    if (to != NULL)
        *from = s;
    return done;
}

size_t mbsrtowcs(wchar_t *to, const char **from, size_t n, mbstate_t *state) {
    return mbsnrtowcs(to, from, UINT_MAX, n, state);
}

size_t wcsnrtombs(char *to, const wchar_t **from, size_t chars, size_t n, mbstate_t *state) {
    const wchar_t *s = *from;
    size_t done = 0;
    for (; chars > 0; chars--, s++) {
        char out[4];
        size_t length = wcrtomb(out, *s, state);
        if (length == (size_t)-1) {
            if (to != NULL)
                *from = s;
            return length;
        }
        if (to != NULL) {
            if (length > n - done)
                break;
            memcpy(to + done, out, length);
        }
        if (*s == 0) {
            if (to != NULL)
                *from = NULL;
            return done;
        }
        done += length;
    }
    if (to != NULL)
        *from = s;
    return done;
}

size_t wcsrtombs(char *to, const wchar_t **from, size_t n, mbstate_t *state) {
    return wcsnrtombs(to, from, UINT_MAX, n, state);
}

/* The older names, in <stdlib.h>. */

int mbtowc(wchar_t *to, const char *s, size_t n) {
    if (s == NULL)
        return 0;
    mbstate_t state = {0};
    size_t length = mbrtowc(to, s, n, &state);
    if (length == (size_t)-2) {
        errno = EILSEQ;
        return -1;
    }
    return (int)length;
}

int mblen(const char *s, size_t n) {
    return mbtowc(NULL, s, n);
}

int wctomb(char *s, wchar_t c) {
    return s == NULL ? 0 : (int)wcrtomb(s, c, NULL);
}

size_t mbstowcs(wchar_t *to, const char *from, size_t n) {
    mbstate_t state = {0};
    return mbsrtowcs(to, &from, n, &state);
}

size_t wcstombs(char *to, const wchar_t *from, size_t n) {
    return wcsrtombs(to, &from, n, NULL);
}

size_t wcslen(const wchar_t *s) {
    size_t n = 0;
    while (s[n] != 0)
        n++;
    return n;
}

size_t wcsnlen(const wchar_t *s, size_t n) {
    size_t i = 0;
    while (i < n && s[i] != 0)
        i++;
    return i;
}

wchar_t *wmemcpy(wchar_t *to, const wchar_t *from, size_t n) {
    return memcpy(to, from, n * sizeof(wchar_t));
}

wchar_t *wmemmove(wchar_t *to, const wchar_t *from, size_t n) {
    return memmove(to, from, n * sizeof(wchar_t));
}

wchar_t *wmemset(wchar_t *s, wchar_t c, size_t n) {
    for (size_t i = 0; i < n; i++)
        s[i] = c;
    return s;
}

int wmemcmp(const wchar_t *a, const wchar_t *b, size_t n) {
    for (size_t i = 0; i < n; i++) {
        if (a[i] != b[i])
            return a[i] < b[i] ? -1 : 1;
    }
    return 0;
}

wchar_t *wmemchr(const wchar_t *s, wchar_t c, size_t n) {
    for (size_t i = 0; i < n; i++) {
        if (s[i] == c)
            return (wchar_t *)s + i;
    }
    return NULL;
}

wchar_t *wcpcpy(wchar_t *to, const wchar_t *from) {
    size_t n = wcslen(from);
    wmemcpy(to, from, n + 1);
    return to + n;
}

wchar_t *wcscpy(wchar_t *to, const wchar_t *from) {
    wcpcpy(to, from);
    return to;
}

wchar_t *wcpncpy(wchar_t *to, const wchar_t *from, size_t n) {
    size_t m = wcsnlen(from, n);
    wmemcpy(to, from, m);
    wmemset(to + m, 0, n - m);
    return to + m;
}

wchar_t *wcsncpy(wchar_t *to, const wchar_t *from, size_t n) {
    wcpncpy(to, from, n);
    return to;
}

wchar_t *wcscat(wchar_t *to, const wchar_t *from) {
    wcscpy(to + wcslen(to), from);
    return to;
}

wchar_t *wcsncat(wchar_t *to, const wchar_t *from, size_t n) {
    size_t m = wcsnlen(from, n);
    wchar_t *end = to + wcslen(to);
    wmemcpy(end, from, m);
    end[m] = 0;
    return to;
}

wchar_t *wcsdup(const wchar_t *s) {
    size_t n = wcslen(s) + 1;
    wchar_t *copy = malloc(n * sizeof(wchar_t));
    return copy == NULL ? NULL : wmemcpy(copy, s, n);
}

int wcsncmp(const wchar_t *a, const wchar_t *b, size_t n) {
    for (; n > 0; n--, a++, b++) {
        if (*a != *b)
            return *a < *b ? -1 : 1;
        if (*a == 0)
            break;
    }
    return 0;
}

int wcscmp(const wchar_t *a, const wchar_t *b) {
    return wcsncmp(a, b, UINT_MAX);
}

int wcsncasecmp(const wchar_t *a, const wchar_t *b, size_t n) {
    for (; n > 0; n--, a++, b++) {
        wint_t c = towlower(*a), d = towlower(*b);
        if (c != d)
            return c < d ? -1 : 1;
        if (c == 0)
            break;
    }
    return 0;
}

int wcscasecmp(const wchar_t *a, const wchar_t *b) {
    return wcsncasecmp(a, b, UINT_MAX);
}

int wcscoll(const wchar_t *a, const wchar_t *b) {
    return wcscmp(a, b);
}

size_t wcsxfrm(wchar_t *to, const wchar_t *from, size_t n) {
    size_t length = wcslen(from);
    if (n > 0) {
        size_t m = length < n ? length : n - 1;
        wmemcpy(to, from, m);
        to[m] = 0;
    }
    return length;
}

wchar_t *wcschr(const wchar_t *s, wchar_t c) {
    return wmemchr(s, c, wcslen(s) + 1);
}

wchar_t *wcsrchr(const wchar_t *s, wchar_t c) {
    for (size_t i = wcslen(s) + 1; i > 0; i--) {
        if (s[i - 1] == c)
            return (wchar_t *)s + i - 1;
    }
    return NULL;
}

wchar_t *wcsstr(const wchar_t *s, const wchar_t *part) {
    size_t n = wcslen(part);
    for (;; s++) {
        if (wcsncmp(s, part, n) == 0)
            return (wchar_t *)s;
        if (*s == 0)
            return NULL;
    }
}

/* How many characters at s are in the set, or, if not in, outside it. */
static size_t span(const wchar_t *s, const wchar_t *set, int in) {
    size_t n = wcslen(set), i = 0;
    while (s[i] != 0 && (wmemchr(set, s[i], n) != NULL) == in)
        i++;
    return i;
}

size_t wcsspn(const wchar_t *s, const wchar_t *set) {
    return span(s, set, 1);
}

size_t wcscspn(const wchar_t *s, const wchar_t *set) {
    return span(s, set, 0);
}

wchar_t *wcspbrk(const wchar_t *s, const wchar_t *set) {
    s += wcscspn(s, set);
    return *s == 0 ? NULL : (wchar_t *)s;
}

wchar_t *wcstok(wchar_t *s, const wchar_t *between, wchar_t **rest) {
    if (s == NULL)
        s = *rest;
    if (s == NULL)
        return NULL;
    s += wcsspn(s, between);
    *rest = NULL;
    if (*s == 0)
        return NULL;
    wchar_t *end = s + wcscspn(s, between);
    if (*end != 0) {
        *end = 0;
        *rest = end + 1;
    }
    return s;
}

/* ---- Numbers: their characters are ASCII ---- */

/* The part of s that may be a number, as octets from malloc, after its blanks,
   whose number is in *blanks. A character that no number has ends it. */
static char *plain(const wchar_t *s, size_t *blanks) {
    size_t skip = 0, n = 0;
    while (iswspace(s[skip]))
        skip++;
    *blanks = skip;
    s += skip;
    while (s[n] > 32 && s[n] < 127)
        n++;
    char *out = malloc(n + 1);
    if (out == NULL)
        return NULL;
    for (size_t i = 0; i < n; i++)
        out[i] = (char)s[i];
    out[n] = 0;
    return out;
}

/* The end of the number, in the string it came from, if there was one. */
static void finish(const wchar_t *s, wchar_t **end, char *text, const char *last, size_t blanks) {
    if (end != NULL)
        *end = (wchar_t *)s + (last == text ? 0 : blanks + (size_t)(last - text));
    free(text);
}

/* What each of them does, with the function of octets that it is like. */
#define NUMBER(type, call)                                                                          \
    size_t blanks;                                                                                  \
    char *last, *text = plain(s, &blanks);                                                          \
    if (text == NULL)                                                                               \
        return 0;                                                                                   \
    type v = call;                                                                                  \
    finish(s, end, text, last, blanks);                                                             \
    return v

long wcstol(const wchar_t *s, wchar_t **end, int base) {
    NUMBER(long, strtol(text, &last, base));
}

unsigned long wcstoul(const wchar_t *s, wchar_t **end, int base) {
    NUMBER(unsigned long, strtoul(text, &last, base));
}

long long wcstoll(const wchar_t *s, wchar_t **end, int base) {
    NUMBER(long long, strtoll(text, &last, base));
}

unsigned long long wcstoull(const wchar_t *s, wchar_t **end, int base) {
    NUMBER(unsigned long long, strtoull(text, &last, base));
}

double wcstod(const wchar_t *s, wchar_t **end) {
    NUMBER(double, strtod(text, &last));
}

float wcstof(const wchar_t *s, wchar_t **end) {
    NUMBER(float, strtof(text, &last));
}

long double wcstold(const wchar_t *s, wchar_t **end) {
    NUMBER(long double, strtold(text, &last));
}

/* ---- Streams ---- */

static wint_t fgetwc_held(FILE *f) {
    char s[4];
    fwide(f, 1);
    int c = fgetc(f);
    if (c < 0x80)
        return c;
    int n = 1, length = length_of(c);
    s[0] = (char)c;
    while (n < length && may_begin(s, n)) {
        c = fgetc(f);
        if (c == EOF)
            break;
        if ((c & 0xc0) != 0x80) {
            ungetc(c, f);
            break;
        }
        s[n++] = (char)c;
    }
    if (n == length && utf8_get(s, n, &c) == n)
        return c;
    __set_error(f);
    errno = EILSEQ;
    return WEOF;
}

wint_t fgetwc(FILE *f) {
    __hold_file(f);
    wint_t r = fgetwc_held(f);
    __release_file(f);
    return r;
}

wint_t getwc(FILE *f) {
    return fgetwc(f);
}

wint_t getwchar(void) {
    return fgetwc(stdin);
}

wint_t ungetwc(wint_t c, FILE *f) {
    char s[4];
    size_t n = wcrtomb(s, c, NULL);
    if (c == WEOF || n == (size_t)-1)
        return WEOF;
    while (n > 0) {
        if (ungetc((unsigned char)s[--n], f) == EOF)
            return WEOF;
    }
    return c;
}

static wchar_t *fgetws_held(wchar_t *s, int n, FILE *f) {
    int i = 0;
    while (i < n - 1) {
        wint_t c = fgetwc(f);
        if (c == WEOF)
            break;
        s[i++] = c;
        if (c == '\n')
            break;
    }
    if (i == 0 || ferror(f))
        return NULL;
    s[i] = 0;
    return s;
}

wchar_t *fgetws(wchar_t *s, int n, FILE *f) {
    __hold_file(f);
    wchar_t *r = fgetws_held(s, n, f);
    __release_file(f);
    return r;
}

static wint_t fputwc_held(wchar_t c, FILE *f) {
    char s[4];
    fwide(f, 1);
    size_t n = wcrtomb(s, c, NULL);
    if (n == (size_t)-1) {
        __set_error(f);
        return WEOF;
    }
    return fwrite(s, 1, n, f) == n ? c : WEOF;
}

wint_t fputwc(wchar_t c, FILE *f) {
    __hold_file(f);
    wint_t r = fputwc_held(c, f);
    __release_file(f);
    return r;
}

wint_t putwc(wchar_t c, FILE *f) {
    return fputwc(c, f);
}

wint_t putwchar(wchar_t c) {
    return fputwc(c, stdout);
}

static int fputws_held(const wchar_t *s, FILE *f) {
    for (; *s != 0; s++) {
        if (fputwc(*s, f) == WEOF)
            return -1;
    }
    return 0;
}

int fputws(const wchar_t *s, FILE *f) {
    __hold_file(f);
    int r = fputws_held(s, f);
    __release_file(f);
    return r;
}

/* What the format and its arguments write, as octets from malloc, or NULL;
   *octets of them, which are *n characters. */
static char *written(const wchar_t *fmt, va_list ap, int *octets, int *n) {
    size_t length = wcstombs(NULL, fmt, 0);
    char *format = length == (size_t)-1 ? NULL : malloc(length + 1);
    if (format == NULL)
        return NULL;
    wcstombs(format, fmt, length + 1);
    va_list again;
    va_copy(again, ap);
    *octets = __wide_format(NULL, 0, format, ap);
    char *out = *octets < 0 ? NULL : malloc((size_t)*octets + 1);
    if (out != NULL) {
        __wide_format(out, (size_t)*octets + 1, format, again);
        *n = utf8_count(out, *octets);
    }
    va_end(again);
    free(format);
    return out;
}

int vfwprintf(FILE *f, const wchar_t *fmt, va_list ap) {
    int octets, n;
    char *s = written(fmt, ap, &octets, &n);
    if (s == NULL)
        return -1;
    int r = fwrite(s, 1, (size_t)octets, f) < (size_t)octets ? -1 : n;
    free(s);
    return r;
}

/* Unlike snprintf, it is an error if s has no room for all of it. */
int vswprintf(wchar_t *s, size_t size, const wchar_t *fmt, va_list ap) {
    int octets, n;
    char *text = written(fmt, ap, &octets, &n);
    if (text == NULL)
        return -1;
    if (size > 0 && (mbstowcs(s, text, size) == (size_t)-1 || (size_t)n >= size))
        s[size - 1] = 0;
    free(text);
    if ((size_t)n >= size) {
        errno = EOVERFLOW;
        return -1;
    }
    return n;
}

int vwprintf(const wchar_t *fmt, va_list ap) {
    return vfwprintf(stdout, fmt, ap);
}

int wprintf(const wchar_t *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vfwprintf(stdout, fmt, ap);
    va_end(ap);
    return r;
}

int fwprintf(FILE *f, const wchar_t *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vfwprintf(f, fmt, ap);
    va_end(ap);
    return r;
}

int swprintf(wchar_t *s, size_t n, const wchar_t *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vswprintf(s, n, fmt, ap);
    va_end(ap);
    return r;
}

size_t wcslcpy(wchar_t *to, const wchar_t *from, size_t size) {
    size_t n = wcslen(from);
    if (size > 0) {
        size_t m = n < size ? n : size - 1;
        wmemcpy(to, from, m);
        to[m] = 0;
    }
    return n;
}

size_t wcslcat(wchar_t *to, const wchar_t *from, size_t size) {
    size_t n = wcsnlen(to, size);
    return n + wcslcpy(to + n, from, size - n);
}

size_t wcsftime(wchar_t *s, size_t max, const wchar_t *format, const struct tm *tm) {
    char f[256], out[512];
    if (wcstombs(f, format, sizeof f) >= sizeof f)
        return 0;
    size_t octets = strftime(out, sizeof out, f, tm);
    if (octets == 0)
        return 0;
    size_t n = mbstowcs(NULL, out, 0);
    if (n >= max)
        return 0;
    mbstowcs(s, out, n + 1);
    return n;
}

/* The reading ones: the format in UTF-8, for __scan. */
int vfwscanf(FILE *f, const wchar_t *fmt, va_list ap) {
    fwide(f, 1);
    return __scan_wide(NULL, f, fmt, ap);
}

int vswscanf(const wchar_t *s, const wchar_t *fmt, va_list ap) {
    return __scan_wide(s, NULL, fmt, ap);
}

int vwscanf(const wchar_t *fmt, va_list ap) {
    return vfwscanf(stdin, fmt, ap);
}

int fwscanf(FILE *f, const wchar_t *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vfwscanf(f, fmt, ap);
    va_end(ap);
    return r;
}

int swscanf(const wchar_t *s, const wchar_t *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vswscanf(s, fmt, ap);
    va_end(ap);
    return r;
}

int wscanf(const wchar_t *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vwscanf(fmt, ap);
    va_end(ap);
    return r;
}
