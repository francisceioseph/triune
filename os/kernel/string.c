/* string.c: memory and string routines of the kernel. Memory is copied as
   whole trytes, which hold any value (spec §11.1); strings are octets, one
   per tryte. */
#include "kernel.h"

void memmove_t(tryte *dst, const tryte *src, word n) {
    if (dst < src || dst >= src + n) {
        /* Forward. When both addresses are as far from a word boundary,
           most of it moves a word, three trytes, at a time. */
        tryte *end = dst + n;
        if (((word)dst - (word)src) % 3 == 0) {
            while (dst < end && (word)dst % 3 != 0) {
                *dst++ = *src++;
                n--;
            }
            word *wd = (word *)dst;
            const word *ws = (const word *)src;
            word *wend = wd + n / 3;
            /* Eight words at a time while there are so many: blocks and
               pages come through here. */
            while (wend - wd >= 8) {
                wd[0] = ws[0];
                wd[1] = ws[1];
                wd[2] = ws[2];
                wd[3] = ws[3];
                wd[4] = ws[4];
                wd[5] = ws[5];
                wd[6] = ws[6];
                wd[7] = ws[7];
                wd += 8;
                ws += 8;
            }
            while (wd < wend)
                *wd++ = *ws++;
            dst = (tryte *)wd;
            src = (const tryte *)ws;
        }
        while (dst < end)
            *dst++ = *src++;
    } else {
        for (word i = n - 1; i >= 0; i--)
            dst[i] = src[i];
    }
}

void memset_t(tryte *dst, word v, word n) {
    tryte t = (tryte)v;
    for (word i = 0; i < n; i++)
        dst[i] = t;
}

word strlen_k(const char *s) {
    word n = 0;
    while (s[n])
        n++;
    return n;
}

/* Compares at most n octets: 0 if equal, else non-zero. */
word strncmp_k(const char *a, const char *b, word n) {
    for (word i = 0; i < n; i++) {
        if (a[i] != b[i])
            return (word)(int)a[i] - (word)(int)b[i];
        if (a[i] == 0)
            return 0;
    }
    return 0;
}

/* Copies at most n octets and pads with zeros, as strncpy does. */
void strncpy_k(char *dst, const char *src, word n) {
    word i = 0;
    for (; i < n && src[i]; i++)
        dst[i] = src[i];
    for (; i < n; i++)
        dst[i] = 0;
}
