/* fnmatch.c: patterns of the shell: * any string, ? any octet, [...] one of a
   class, [!...] one outside it, \c the octet c. */
#include <ctype.h>
#include <fnmatch.h>
#include <string.h>

static const char *const classes[] = {"alnum", "alpha", "blank", "cntrl", "digit", "graph",
                                      "lower", "print", "punct", "space", "upper", "xdigit"};

/* Whether c is in the class whose name is the n octets at name. */
static int in_class(const char *name, int n, int c) {
    int k = 0;
    while (k < 12 && (strncmp(classes[k], name, n) != 0 || classes[k][n] != 0))
        k++;
    switch (k) {
    case 0: return isalnum(c);
    case 1: return isalpha(c);
    case 2: return isblank(c);
    case 3: return iscntrl(c);
    case 4: return isdigit(c);
    case 5: return isgraph(c);
    case 6: return islower(c);
    case 7: return isprint(c);
    case 8: return ispunct(c);
    case 9: return isspace(c);
    case 10: return isupper(c);
    case 11: return isxdigit(c);
    }
    return 0;
}

/* One octet of the class at p, maybe behind a backslash or as [.x.] or [=x=];
   *end is what follows. */
static int member(const char *p, int flags, const char **end) {
    if (*p == '\\' && !(flags & FNM_NOESCAPE) && p[1] != 0)
        p++;
    else if (*p == '[' && (p[1] == '.' || p[1] == '=') && p[2] != 0 && p[3] == p[1] && p[4] == ']') {
        *end = p + 5;
        return (unsigned char)p[2];
    }
    *end = p + 1;
    return (unsigned char)*p;
}

/* Whether c is in the class after the '[' at p: 1 or 0, with *end after its
   ']', or -1 if it has none. */
static int in_brackets(const char *p, int c, int flags, const char **end) {
    p++;
    int negate = *p == '!' || *p == '^';
    p += negate;
    int found = 0;
    for (const char *first = p; *p != ']' || p == first;) {
        if (*p == 0 || (*p == '/' && (flags & FNM_PATHNAME)))
            return -1;
        if (*p == '[' && p[1] == ':') {
            const char *close = strstr(p + 2, ":]");
            if (close != NULL) {
                found |= in_class(p + 2, (int)(close - p) - 2, c) != 0;
                p = close + 2;
                continue;
            }
        }
        int low = member(p, flags, &p);
        int high = low;
        if (*p == '-' && p[1] != ']' && p[1] != 0)
            high = member(p + 1, flags, &p);
        found |= c >= low && c <= high;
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
        int c = (unsigned char)*s;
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
        const char *next = p + 1;
        int same = 0;
        if (*p == '?')
            same = wild;
        else {
            int in = *p == '[' ? in_brackets(p, c, flags, &next) : -1;
            if (in >= 0)
                same = in && wild;
            else {
                next = p + 1;
                if (*p == '\\' && !(flags & FNM_NOESCAPE) && p[1] != 0) {
                    p++;
                    next++;
                }
                same = c != 0 && (unsigned char)*p == c;
            }
        }
        if (same) {
            p = next;
            s++;
            continue;
        }
        if (star == NULL || *from == 0 || (*from == '/' && (flags & FNM_PATHNAME)))
            return FNM_NOMATCH;
        from++;
        s = from;
        p = star;
    }
}
