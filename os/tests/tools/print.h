// A small printf, with %t for the trits of a __tword and %l for a long: a program with it
// needs little of the C library.
#include <stdarg.h>
#include <string.h>
#include <unistd.h>

static void putc_(char c) { write(1, &c, 1); }
static void puts_(const char *s) { while (*s) putc_(*s++); }
static void putu(unsigned long v) {
    char buf[24]; int n = 0;
    do { buf[n++] = (char)('0' + v % 10); v /= 10; } while (v);
    while (n) putc_(buf[--n]);
}
static void putl(long v) { if (v < 0) { putc_('-'); putu(-(unsigned long)v); } else putu(v); }
static void putt(__tword w) {
    char buf[30]; int n = 0;
    if (w == 0) { putc_('0'); return; }
    while (w != 0) {
        __tword d = w % 3;
        if (d == 2 || d == -1) { buf[n++] = 'T'; w = (w + 1) / 3; }
        else if (d == -2 || d == 1) { buf[n++] = '1'; w = (w - 1) / 3; }
        else { buf[n++] = '0'; w = w / 3; }
    }
    while (n) putc_(buf[--n]);
}
static void print(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    for (; *fmt; fmt++) {
        if (*fmt != '%') { putc_(*fmt); continue; }
        fmt++;
        if (*fmt == 'd') putl(va_arg(ap, int));
        else if (*fmt == 'u') putu(va_arg(ap, unsigned));
        else if (*fmt == 'l') { fmt++; if (*fmt == 'u') putu(va_arg(ap, unsigned long)); else putl(va_arg(ap, long)); }
        else if (*fmt == 's') puts_(va_arg(ap, const char *));
        else if (*fmt == 'c') putc_((char)va_arg(ap, int));
        else if (*fmt == 't') putt(va_arg(ap, __tword));
        else putc_(*fmt);
    }
    va_end(ap);
}
