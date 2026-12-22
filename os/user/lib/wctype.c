/* wctype.c: classes of characters, their case and their width (ADR-0096). */
#include <ctype.h>
#include <string.h>
#include <wchar.h>
#include <wctype.h>
#include "unicode.h"

/* Whether c is in one of the n ranges at r, which are in order. */
static int within(const struct range *r, int n, int c) {
    int low = 0;
    while (low < n) {
        int middle = (low + n) / 2;
        if (c > r[middle].last)
            low = middle + 1;
        else if (c < r[middle].first)
            n = middle;
        else
            return 1;
    }
    return 0;
}

static int changed(const struct shift *s, int n, int c) {
    int low = 0;
    while (low < n) {
        int middle = (low + n) / 2;
        if (c > s[middle].last)
            low = middle + 1;
        else if (c < s[middle].first)
            n = middle;
        else
            return (c - s[middle].first) % s[middle].step == 0 ? c + s[middle].distance : c;
    }
    return c;
}

#define COUNT(table) (int)(sizeof table / sizeof table[0])

wint_t towupper(wint_t c) {
    return c < 128 ? toupper(c) : changed(to_upper, COUNT(to_upper), c);
}

wint_t towlower(wint_t c) {
    return c < 128 ? tolower(c) : changed(to_lower, COUNT(to_lower), c);
}

int iswalpha(wint_t c) {
    return c < 128 ? isalpha(c) : within(letters, COUNT(letters), c);
}

int iswdigit(wint_t c) {
    return isdigit(c);
}

int iswxdigit(wint_t c) {
    return isxdigit(c);
}

int iswalnum(wint_t c) {
    return iswdigit(c) || iswalpha(c);
}

int iswlower(wint_t c) {
    return c < 128 ? islower(c) : towupper(c) != c || c == 0xdf;
}

int iswupper(wint_t c) {
    return c < 128 ? isupper(c) : towlower(c) != c;
}

int iswblank(wint_t c) {
    return isblank(c) || (c > 127 && iswspace(c) && c != 0x85 && c != 0x2028 && c != 0x2029);
}

/* The blanks that a line may not be broken at, U+00A0, U+2007 and U+202F, are
   no space, as in other C libraries. */
int iswspace(wint_t c) {
    return c < 128 ? isspace(c)
                   : c == 0x85 || c == 0x1680 || (c >= 0x2000 && c <= 0x200a && c != 0x2007)
            || c == 0x2028 || c == 0x2029 || c == 0x205f || c == 0x3000;
}

int iswcntrl(wint_t c) {
    return iscntrl(c) || (c >= 0x80 && c < 0xa0) || c == 0x2028 || c == 0x2029;
}

/* What is no character at all is not printed either: the halves of pairs of
   UTF-16, and the last two of each 65536. */
int iswprint(wint_t c) {
    return c < 128 ? isprint(c)
                   : c <= 0x10ffff && !iswcntrl(c) && (c < 0xd800 || c > 0xdfff) && (c & 0xfffe) != 0xfffe;
}

int iswgraph(wint_t c) {
    return iswprint(c) && !iswspace(c) && c != ' ';
}

int iswpunct(wint_t c) {
    return iswgraph(c) && !iswalnum(c);
}

static const char *const classes[] = {"alnum", "alpha", "blank", "cntrl", "digit", "graph",
                                      "lower", "print", "punct", "space", "upper", "xdigit"};

wctype_t wctype(const char *name) {
    for (int i = 0; i < 12; i++) {
        if (strcmp(classes[i], name) == 0)
            return i + 1;
    }
    return 0;
}

int iswctype(wint_t c, wctype_t class) {
    switch (class) {
    case 1: return iswalnum(c);
    case 2: return iswalpha(c);
    case 3: return iswblank(c);
    case 4: return iswcntrl(c);
    case 5: return iswdigit(c);
    case 6: return iswgraph(c);
    case 7: return iswlower(c);
    case 8: return iswprint(c);
    case 9: return iswpunct(c);
    case 10: return iswspace(c);
    case 11: return iswupper(c);
    case 12: return iswxdigit(c);
    }
    return 0;
}

wctrans_t wctrans(const char *name) {
    return strcmp(name, "toupper") == 0 ? 1 : strcmp(name, "tolower") == 0 ? 2 : 0;
}

wint_t towctrans(wint_t c, wctrans_t change) {
    return change == 1 ? towupper(c) : change == 2 ? towlower(c) : c;
}

int wcwidth(wchar_t c) {
    if (c == 0)
        return 0;
    if (!iswprint(c))
        return -1;
    return c < 0x300 ? 1 : within(narrow, COUNT(narrow), c) ? 0 : within(broad, COUNT(broad), c) ? 2 : 1;
}

int wcswidth(const wchar_t *s, size_t n) {
    int width = 0;
    for (; n > 0 && *s != 0; n--, s++) {
        int w = wcwidth(*s);
        if (w < 0)
            return -1;
        width += w;
    }
    return width;
}
