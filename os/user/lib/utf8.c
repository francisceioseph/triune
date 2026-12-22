/* utf8.c: text in UTF-8 (ADR-0096). */
#include <utf8.h>
#include <wchar.h>

int utf8_get(const char *s, int n, int *c) {
    const unsigned char *u = (const unsigned char *)s;
    int first = u[0];
    *c = first;
    if (first < 0x80)
        return 1;
    *c = 0xdc00 + first;
    /* The second octet is of a smaller range after some of the first ones, so
       that nothing is written longer than it must be, no half of a pair of
       UTF-16 is a character, and none is past U+10FFFF. */
    int length = first >= 0xf0 ? 4 : first >= 0xe0 ? 3 : 2;
    int low = first == 0xe0 ? 0xa0 : first == 0xf0 ? 0x90 : 0x80;
    int high = first == 0xed ? 0x9f : first == 0xf4 ? 0x8f : 0xbf;
    if (first < 0xc2 || first > 0xf4 || n < 2 || u[1] < low || u[1] > high)
        return 1;
    int v = first & (0xff >> (length + 1));
    v = v << 6 | (u[1] & 63);
    for (int i = 2; i < length; i++) {
        if (i >= n || (u[i] & 0xc0) != 0x80)
            return 1;
        v = v << 6 | (u[i] & 63);
    }
    *c = v;
    return length;
}

int utf8_put(char *s, int c) {
    if (c < 0x80 || (c >= 0xdc80 && c <= 0xdcff)) {
        s[0] = (char)(c & 0xff);
        return 1;
    }
    int length = c < 0x800 ? 2 : c < 0x10000 ? 3 : 4;
    for (int i = length - 1; i > 0; i--) {
        s[i] = (char)(0x80 | (c & 63));
        c >>= 6;
    }
    s[0] = (char)((0xf00 >> length & 0xff) | c);
    return length;
}

int utf8_after(const char *s, int n, int i) {
    int c;
    return i >= n ? n : i + utf8_get(s + i, n - i, &c);
}

int utf8_before(const char *s, int i) {
    if (i <= 0)
        return 0;
    /* The octets of a character after its first are 0x80 to 0xBF. */
    int first = i - 1;
    while (first > 0 && i - first < 4 && (s[first] & 0xc0) == 0x80)
        first--;
    int c;
    return first + utf8_get(s + first, i - first, &c) == i ? first : i - 1;
}

int utf8_count(const char *s, int n) {
    int k = 0;
    for (int i = 0; i < n; k++) {
        int c = (unsigned char)s[i];
        i += c < 0x80 ? 1 : utf8_get(s + i, n - i, &c);
    }
    return k;
}

int utf8_offset(const char *s, int n, int k) {
    int i = 0;
    for (; k > 0 && i < n; k--) {
        int c = (unsigned char)s[i];
        i += c < 0x80 ? 1 : utf8_get(s + i, n - i, &c);
    }
    return i;
}

int utf8_width(int c) {
    if (c < 0x300)
        return 1;
    int w = wcwidth(c);
    return w < 0 ? 1 : w;
}

int utf8_columns(const char *s, int n) {
    int w = 0;
    for (int i = 0; i < n;) {
        int c = (unsigned char)s[i];
        i += c < 0x80 ? 1 : utf8_get(s + i, n - i, &c);
        w += c < 0x300 ? 1 : utf8_width(c);
    }
    return w;
}
