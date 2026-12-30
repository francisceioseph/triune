/* fnmatch.c: patterns of the shell: * any string, ? any character, [...] one of
   a class, [!...] one outside it, \c the character c. The characters are those
   of UTF-8 (ADR-0096). */
#include <fnmatch.h>
#include <string.h>
#include <utf8.h>
#include <wctype.h>

/* Whether c is in the class whose name is the n octets at name, where a backslash may
   stand before each. */
static int in_class(const char *name, int n, int c, int flags) {
    char text[8];
    int k = 0;
    for (int i = 0; i < n; i++) {
        if (name[i] == '\\' && !(flags & FNM_NOESCAPE) && i + 1 < n)
            i++;
        if (k == (int)sizeof text - 1)
            return 0;
        text[k++] = name[i];
    }
    text[k] = 0;
    wctype_t class = wctype(text);
    return iswctype(c, class) != 0
        || ((flags & FNM_CASEFOLD) && (iswctype(towlower(c), class) || iswctype(towupper(c), class)));
}

/* The character at s, of a string with a 0 at its end; returns its length. */
static int next(const char *s, int *c) {
    *c = (unsigned char)*s;
    return *c < 0x80 ? 1 : utf8_get(s, 4, c);
}

/* One character of the class at p, maybe behind a backslash or as [.x.] or
   [=x=]; *end is what follows. */
static int member(const char *p, int flags, const char **end) {
    int c;
    if (*p == '\\' && !(flags & FNM_NOESCAPE) && p[1] != 0)
        p++;
    else if (*p == '[' && (p[1] == '.' || p[1] == '=') && p[2] != 0) {
        const char *of = p + 2 + (p[2] == '\\' && !(flags & FNM_NOESCAPE) && p[3] != 0);
        const char *after = of + next(of, &c);
        if (after[0] == p[1] && after[1] == ']') {
            *end = after + 2;
            return c;
        }
    }
    *end = p + next(p, &c);
    return c;
}

static int between(int c, int low, int high) {
    return c >= low && c <= high;
}

/* Whether c is in the class after the '[' at p: 1 or 0, with *end after its
   ']', or -1 if it has none. */
static int in_brackets(const char *p, int c, int flags, const char **end) {
    p++;
    int negate = *p == '!' || *p == '^';
    p += negate;
    int found = 0;
    for (const char *first = p; *p != ']' || p == first;) {
        if (*p == 0)
            return -1;
        if (*p == '[' && p[1] == ':') {
            const char *close = strstr(p + 2, ":]");
            if (close != NULL) {
                found |= in_class(p + 2, (int)(close - p) - 2, c, flags);
                p = close + 2;
                continue;
            }
        }
        int low = member(p, flags, &p);
        int high = low;
        if (*p == '-' && p[1] != ']' && p[1] != 0)
            high = member(p + 1, flags, &p);
        found |= between(c, low, high)
            || ((flags & FNM_CASEFOLD) && (between(towlower(c), low, high) || between(towupper(c), low, high)));
    }
    *end = p + 1;
    return found != negate;
}

int fnmatch(const char *p, const char *s, int flags) {
    const char *start = s;
    /* Where the last * was, and what it matches so far: the only one that has
       to match more when the rest does not. */
    const char *star = NULL, *from = NULL;
    for (;;) {
        int c, length = next(s, &c);
        int hidden = c == '.' && (flags & FNM_PERIOD)
            && (s == start || ((flags & FNM_PATHNAME) && s[-1] == '/'));
        int wild = c != 0 && !hidden && (c != '/' || !(flags & FNM_PATHNAME));
        if (*p == '*' && !hidden) {
            while (*p == '*')
                p++;
            star = p;
            from = s;
            continue;
        }
        if (*p == 0 && c == 0)
            return 0;
        const char *after = p + 1;
        int same = 0;
        if (*p == '?')
            same = wild;
        else {
            int in = *p == '[' ? in_brackets(p, c, flags, &after) : -1;
            if (in >= 0)
                same = in && wild;
            else {
                if (*p == '\\' && !(flags & FNM_NOESCAPE) && p[1] != 0)
                    p++;
                int want;
                after = p + next(p, &want);
                same = c != 0
                    && (want == c || ((flags & FNM_CASEFOLD) && towlower(want) == towlower(c)));
            }
        }
        if (same) {
            p = after;
            s += length;
            continue;
        }
        if (star == NULL || *from == 0 || (*from == '/' && (flags & FNM_PATHNAME)))
            return FNM_NOMATCH;
        from += next(from, &length);
        s = from;
        p = star;
    }
}
