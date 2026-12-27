/* inet.c: the numbers and the addresses of the network, as octets and as text. */
#include <arpa/inet.h>
#include <errno.h>
#include <stdio.h>
#include <string.h>

unsigned int htonl(unsigned int v) {
    return v >> 24 | (v >> 8 & 0xff00) | (v & 0xff00) << 8 | v << 24;
}

unsigned int ntohl(unsigned int v) {
    return htonl(v);
}

unsigned short htons(unsigned short v) {
    return (unsigned short)(v >> 8 | v << 8);
}

unsigned short ntohs(unsigned short v) {
    return htons(v);
}

/* A number at *s, in base 8, 10 or 16 as in C, of at most most. */
static int part(const char **s, unsigned int most, unsigned int *v) {
    unsigned int base = 10;
    int any = 0;
    *v = 0;
    if (**s == '0') {
        base = 8;
        any = 1;
        (*s)++;
        if (**s == 'x' || **s == 'X') {
            base = 16;
            any = 0;
            (*s)++;
        }
    }
    for (;; (*s)++) {
        int c = **s;
        unsigned int d = c >= '0' && c <= '9'   ? (unsigned int)(c - '0')
                         : c >= 'a' && c <= 'f' ? (unsigned int)(c - 'a') + 10
                         : c >= 'A' && c <= 'F' ? (unsigned int)(c - 'A') + 10
                                                : 16;
        if (d >= base)
            return any && *v <= most;
        if (*v > (most - d) / base)
            return 0;
        *v = *v * base + d;
        any = 1;
    }
}

/* One to four parts: the last fills what the others leave. */
int inet_aton(const char *s, struct in_addr *a) {
    unsigned int v = 0;
    for (int i = 0; i < 4; i++) {
        unsigned int p;
        if (!part(&s, i == 0 ? 0xffffffff : 0xffffffff >> 8 * i, &p))
            return 0;
        if (*s != '.') {
            if (*s != 0 && *s != ' ' && *s != '\n' && *s != '\t')
                return 0;
            a->s_addr = htonl(v | p);
            return 1;
        }
        if (p > 255)
            return 0;
        v |= p << (24 - 8 * i);
        s++;
    }
    return 0;
}

in_addr_t inet_addr(const char *s) {
    struct in_addr a;
    return inet_aton(s, &a) ? a.s_addr : INADDR_NONE;
}

/* Exactly four decimal numbers. */
int inet_pton(int family, const char *s, void *a) {
    unsigned char out[4];
    if (family != AF_INET) {
        errno = EAFNOSUPPORT;
        return -1;
    }
    for (int i = 0; i < 4; i++) {
        int v = 0, n = 0;
        while (*s >= '0' && *s <= '9' && n < 3) {
            v = v * 10 + *s++ - '0';
            n++;
        }
        if (n == 0 || v > 255 || *s != (i < 3 ? '.' : 0))
            return 0;
        s++;
        out[i] = (unsigned char)v;
    }
    memcpy(a, out, 4);
    return 1;
}

const char *inet_ntop(int family, const void *a, char *s, socklen_t n) {
    const unsigned char *p = a;
    if (family != AF_INET) {
        errno = EAFNOSUPPORT;
        return NULL;
    }
    if (snprintf(s, n, "%d.%d.%d.%d", p[0], p[1], p[2], p[3]) >= (int)n) {
        errno = ENOSPC;
        return NULL;
    }
    return s;
}

char *inet_ntoa(struct in_addr a) {
    static char s[INET_ADDRSTRLEN];
    inet_ntop(AF_INET, &a, s, sizeof s);
    return s;
}
