/* iconv.c: <iconv.h> and <uchar.h>. */
#include <errno.h>
#include <iconv.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <uchar.h>
#include <utf8.h>

enum { ASCII, LATIN1, UTF8, UTF16, UTF32 };

static const struct code {
    const char *name;
    int kind, low_first, marked;  /* marked: a mark may say which octet is first */
} codes[] = {
    {"UTF-8", UTF8}, {"UTF8", UTF8}, {"US-ASCII", ASCII}, {"ASCII", ASCII}, {"C", ASCII},
    {"POSIX", ASCII}, {"ISO-8859-1", LATIN1}, {"ISO8859-1", LATIN1}, {"LATIN1", LATIN1},
    {"UTF-16", UTF16, 0, 1}, {"UTF-16BE", UTF16, 0}, {"UTF-16LE", UTF16, 1},
    {"UTF-32", UTF32, 0, 1}, {"UTF-32BE", UTF32, 0}, {"UTF-32LE", UTF32, 1},
    {"UCS-4", UTF32, 0}, {"UCS-2", UTF16, 0},
};

struct __iconv {
    struct code to, from;
};

/* The name may end in //TRANSLIT or //IGNORE, which change nothing here. */
static const struct code *find(const char *name) {
    size_t n = strcspn(name, "/");
    if (n == 0)
        return &codes[0];
    for (size_t i = 0; i < sizeof codes / sizeof codes[0]; i++) {
        if (strlen(codes[i].name) == n && strncasecmp(codes[i].name, name, n) == 0)
            return &codes[i];
    }
    return NULL;
}

iconv_t iconv_open(const char *to, const char *from) {
    const struct code *t = find(to), *f = find(from);
    if (t == NULL || f == NULL) {
        errno = EINVAL;
        return (iconv_t)-1;
    }
    iconv_t c = malloc(sizeof *c);
    if (c == NULL)
        return (iconv_t)-1;
    c->to = *t;
    c->from = *f;
    return c;
}

int iconv_close(iconv_t c) {
    free(c);
    return 0;
}

static unsigned long number(const char *s, int n, int low_first) {
    unsigned long v = 0;
    for (int i = 0; i < n; i++)
        v = v << 8 | (unsigned char)s[low_first ? n - 1 - i : i];
    return v;
}

static void put_number(char *s, int n, int low_first, unsigned long v) {
    for (int i = 0; i < n; i++, v >>= 8)
        s[low_first ? i : n - 1 - i] = (char)(v & 255);
}

/* How many octets the next character takes of the n at s: 0 if more must come, or -1
   if it is none. */
static int get(const struct code *from, const char *s, size_t n, unsigned long *c) {
    *c = (unsigned char)*s;
    switch (from->kind) {
    case ASCII: return *c < 128 ? 1 : -1;
    case LATIN1: return 1;
    case UTF8: {
        int v;
        int octets = utf8_get(s, n > 4 ? 4 : (int)n, &v);
        if (v < 0xdc80 || v > 0xdcff) {
            *c = (unsigned long)v;
            return octets;
        }
        /* It may only be cut short: with any octets after it, would it be one? */
        mbstate_t state;
        wchar_t w;
        memset(&state, 0, sizeof state);
        return mbrtowc(&w, s, n, &state) == (size_t)-2 ? 0 : -1;
    }
    case UTF16:
        if (n < 2)
            return 0;
        *c = number(s, 2, from->low_first);
        if (*c >= 0xdc00 && *c < 0xe000)
            return -1;
        if (*c < 0xd800 || *c >= 0xe000)
            return 2;
        if (n < 4)
            return 0;
        unsigned long low = number(s + 2, 2, from->low_first);
        if (low < 0xdc00 || low >= 0xe000)
            return -1;
        *c = 0x10000 + ((*c - 0xd800) << 10 | (low - 0xdc00));
        return 4;
    default:
        if (n < 4)
            return 0;
        *c = number(s, 4, from->low_first);
        return *c > 0x10ffff || (*c >= 0xd800 && *c < 0xe000) ? -1 : 4;
    }
}

/* Writes c to s, which has room; returns the octets, or 0 if the code has no c. */
static int put(const struct code *to, char *s, unsigned long c) {
    switch (to->kind) {
    case ASCII:
    case LATIN1:
        *s = (char)c;
        return c < (to->kind == ASCII ? 128 : 256);
    case UTF8: return utf8_put(s, (int)c);
    case UTF16:
        if (c < 0x10000) {
            put_number(s, 2, to->low_first, c);
            return 2;
        }
        put_number(s, 2, to->low_first, 0xd800 + ((c - 0x10000) >> 10));
        put_number(s + 2, 2, to->low_first, 0xdc00 + ((c - 0x10000) & 0x3ff));
        return 4;
    default: put_number(s, 4, to->low_first, c); return 4;
    }
}

/* Returns how many characters became '?', since the other code has none for them. */
size_t iconv(iconv_t c, char **in, size_t *in_left, char **out, size_t *out_left) {
    size_t lost = 0;
    if (in == NULL || *in == NULL)
        return 0;
    while (*in_left > 0) {
        unsigned long v;
        int n = get(&c->from, *in, *in_left, &v);
        if (n <= 0) {
            errno = n == 0 ? EINVAL : EILSEQ;
            return (size_t)-1;
        }
        if (c->from.marked) {
            unsigned long turned = c->from.kind == UTF16 ? 0xfffe : 0xfffe0000UL;
            c->from.marked = 0;
            c->from.low_first = v == turned;
            if (v == turned || v == 0xfeff) {
                *in += n;
                *in_left -= (size_t)n;
                continue;
            }
        }
        char s[4];
        int m = put(&c->to, s, v);
        int none = m == 0;
        if (none)
            m = put(&c->to, s, '?');
        if ((size_t)m > *out_left) {
            errno = E2BIG;
            return (size_t)-1;
        }
        lost += (size_t)none;
        memcpy(*out, s, (size_t)m);
        *out += m;
        *out_left -= (size_t)m;
        *in += n;
        *in_left -= (size_t)n;
    }
    return lost;
}

/* <uchar.h>. A state that holds the second half of a pair of UTF-16 has __n 8 and more;
   one that waits for it has __n 16. */
#define HALF 8
#define WAITS 16

static mbstate_t *or_own(mbstate_t *state, mbstate_t *own) {
    return state == NULL ? own : state;
}

size_t mbrtoc32(char32_t *to, const char *s, size_t n, mbstate_t *state) {
    static mbstate_t own;
    wchar_t w = 0;
    size_t r = mbrtowc(s == NULL ? NULL : &w, s, n, or_own(state, &own));
    if (to != NULL && s != NULL && r != (size_t)-1 && r != (size_t)-2)
        *to = (char32_t)w;
    return r;
}

size_t c32rtomb(char *s, char32_t c, mbstate_t *state) {
    static mbstate_t own;
    return wcrtomb(s, (wchar_t)c, or_own(state, &own));
}

size_t mbrtoc16(char16_t *to, const char *s, size_t n, mbstate_t *state) {
    static mbstate_t own;
    state = or_own(state, &own);
    if (state->__n == HALF) {
        if (to != NULL)
            *to = (char16_t)((unsigned char)state->__s[0] | (unsigned char)state->__s[1] << 8);
        memset(state, 0, sizeof *state);
        return (size_t)-3;
    }
    char32_t c = 0;
    size_t r = mbrtoc32(&c, s, n, state);
    if (r == (size_t)-1 || r == (size_t)-2 || s == NULL)
        return r;
    if (c >= 0x10000) {
        unsigned low = 0xdc00 + ((c - 0x10000) & 0x3ff);
        state->__n = HALF;
        state->__s[0] = (char)(low & 255);
        state->__s[1] = (char)(low >> 8);
        c = 0xd800 + ((c - 0x10000) >> 10);
    }
    if (to != NULL)
        *to = (char16_t)c;
    return r;
}

size_t c16rtomb(char *s, char16_t c, mbstate_t *state) {
    static mbstate_t own;
    state = or_own(state, &own);
    if (s == NULL) {
        memset(state, 0, sizeof *state);
        return 1;
    }
    if (state->__n == WAITS) {
        unsigned high = (unsigned)((unsigned char)state->__s[0] | (unsigned char)state->__s[1] << 8);
        memset(state, 0, sizeof *state);
        if (c < 0xdc00 || c >= 0xe000) {
            errno = EILSEQ;
            return (size_t)-1;
        }
        return c32rtomb(s, 0x10000 + ((high - 0xd800) << 10 | (c - 0xdc00u)), state);
    }
    if (c >= 0xd800 && c < 0xdc00) {
        state->__n = WAITS;
        state->__s[0] = (char)(c & 255);
        state->__s[1] = (char)(c >> 8);
        return 0;
    }
    return c32rtomb(s, c, state);
}
