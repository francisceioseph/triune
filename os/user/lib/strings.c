/* strings.c: the parts of <string.h>, <strings.h> and <libgen.h> that few
   programs need. */
#include <ctype.h>
#include <errno.h>
#include <libgen.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <endian.h>
#include <string.h>
#include <strings.h>
#include <unistd.h>

/* There is one locale, whose order is that of the octets. */
int strcoll(const char *a, const char *b) {
    return strcmp(a, b);
}

size_t strxfrm(char *dst, const char *src, size_t n) {
    return strlcpy(dst, src, n);
}

char *stpcpy(char *dst, const char *src) {
    size_t n = strlen(src);
    memcpy(dst, src, n + 1);
    return dst + n;
}

char *stpncpy(char *dst, const char *src, size_t n) {
    size_t m = strnlen(src, n);
    memcpy(dst, src, m);
    memset(dst + m, 0, n - m);
    return dst + m;
}

size_t strlcpy(char *dst, const char *src, size_t size) {
    size_t n = strlen(src);
    if (size > 0) {
        size_t m = n < size ? n : size - 1;
        memcpy(dst, src, m);
        dst[m] = 0;
    }
    return n;
}

size_t strlcat(char *dst, const char *src, size_t size) {
    size_t n = strnlen(dst, size);
    return n + strlcpy(dst + n, src, size - n);
}

char *strncat(char *dst, const char *src, size_t n) {
    size_t m = strnlen(src, n);
    char *end = dst + strlen(dst);
    memcpy(end, src, m);
    end[m] = 0;
    return dst;
}

size_t strspn(const char *s, const char *set) {
    size_t n = 0;
    while (s[n] != 0 && strchr(set, s[n]) != NULL)
        n++;
    return n;
}

size_t strcspn(const char *s, const char *set) {
    size_t n = 0;
    while (s[n] != 0 && strchr(set, s[n]) == NULL)
        n++;
    return n;
}

char *strpbrk(const char *s, const char *set) {
    s += strcspn(s, set);
    return *s == 0 ? NULL : (char *)s;
}

char *strtok_r(char *s, const char *separators, char **rest) {
    if (s == NULL)
        s = *rest;
    s += strspn(s, separators);
    char *end = s + strcspn(s, separators);
    *rest = *end == 0 ? end : end + 1;
    if (end == s)
        return NULL;
    *end = 0;
    return s;
}

char *strtok(char *s, const char *separators) {
    static char *rest;
    if (s == NULL && rest == NULL)
        return NULL;
    return strtok_r(s, separators, &rest);
}

size_t strnlen(const char *s, size_t n) {
    size_t i = 0;
    while (i < n && s[i] != 0)
        i++;
    return i;
}

char *strndup(const char *s, size_t n) {
    size_t m = strnlen(s, n);
    char *copy = malloc(m + 1);
    if (copy != NULL) {
        memcpy(copy, s, m);
        copy[m] = 0;
    }
    return copy;
}

int strerror_r(int err, char *buf, size_t size) {
    return strlcpy(buf, strerror(err), size) < size ? 0 : ERANGE;
}

char *strsignal(int signal) {
    static char text[32];
    char name[SIG2STR_MAX];
    if (sig2str(signal, name) < 0)
        snprintf(text, sizeof text, "signal %d", signal);
    else
        snprintf(text, sizeof text, "SIG%s", name);
    return text;
}

void *memchr(const void *p, int c, size_t n) {
    const unsigned char *s = p;
    for (size_t i = 0; i < n; i++) {
        if (s[i] == (unsigned char)c)
            return (void *)(s + i);
    }
    return NULL;
}

void *memccpy(void *dst, const void *src, int c, size_t n) {
    const char *end = memchr(src, c, n);
    memcpy(dst, src, end == NULL ? n : (size_t)(end - (const char *)src) + 1);
    return end == NULL ? NULL : (char *)dst + (end - (const char *)src) + 1;
}

void *memmem(const void *p, size_t n, const void *part, size_t m) {
    const char *s = p;
    for (size_t i = 0; i + m <= n; i++) {
        if (memcmp(s + i, part, m) == 0)
            return (void *)(s + i);
    }
    return NULL;
}

int strncasecmp(const char *a, const char *b, size_t n) {
    for (size_t i = 0; i < n; i++) {
        int c = tolower((unsigned char)a[i]), d = tolower((unsigned char)b[i]);
        if (c != d || c == 0)
            return c - d;
    }
    return 0;
}

int strcasecmp(const char *a, const char *b) {
    return strncasecmp(a, b, strlen(a) + 1);
}

int ffsll(long long i) {
    if (i == 0)
        return 0;
    /* The lowest bit is the same in −i, and a trit machine has no other way to
       it than to divide. */
    int n = 1;
    while (i % 2 == 0) {
        i /= 2;
        n++;
    }
    return n;
}

int ffsl(long i) {
    return ffsll(i);
}

int ffs(int i) {
    return ffsll(i);
}

/* Takes the '/' at the end of path away, and returns where its last name
   begins. */
static char *last_name(char *path) {
    size_t n = strlen(path);
    while (n > 1 && path[n - 1] == '/')
        n--;
    path[n] = 0;
    char *slash = strrchr(path, '/');
    return slash == NULL || n == 1 ? path : slash + 1;
}

char *basename(char *path) {
    return path == NULL || *path == 0 ? "." : last_name(path);
}

char *dirname(char *path) {
    if (path == NULL || *path == 0)
        return ".";
    char *name = last_name(path);
    if (name == path)
        return *path == '/' ? "/" : ".";
    while (name > path + 1 && name[-1] == '/')
        name--;
    *name = 0;
    return path;
}

void swab(const void *from, void *to, ssize_t n) {
    const char *f = from;
    char *t = to;
    for (; n > 1; n -= 2, f += 2, t += 2) {
        char c = f[0];
        t[0] = f[1];
        t[1] = c;
    }
}

/* Numbers with their octets turned round, for <endian.h>. */
uint16_t __turn16(uint16_t v) {
    return (uint16_t)(v >> 8 | v << 8);
}

uint32_t __turn32(uint32_t v) {
    return (uint32_t)__turn16((uint16_t)v) << 16 | __turn16((uint16_t)(v >> 16));
}

uint64_t __turn64(uint64_t v) {
    return (uint64_t)__turn32((uint32_t)v) << 32 | __turn32((uint32_t)(v >> 32));
}
