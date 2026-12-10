/* printf.c: the kernel's own output, written straight to the console's TX
   register (spec §9.8). It never sleeps, so it works anywhere. */
#include "kernel.h"

#define TX ((volatile word *)(word)-2187)

void kputc(word c) {
    *TX = c;
}

void kputs(const char *s) {
    while (*s) {
        kputc((word)*s);
        s++;
    }
}

/* Writes v in decimal. */
void kputnum(word v) {
    char digits[32];
    word n = 0;
    if (v < 0) {
        kputc('-');
        v = -v;
    }
    do {
        digits[n] = (char)(int)(v % 10) + '0';
        n++;
        v = v / 10;
    } while (v != 0);
    while (n > 0) {
        n--;
        kputc((word)digits[n]);
    }
}

_Noreturn void panic(const char *s) {
    kputs("panic: ");
    kputs(s);
    kputs("\n");
    sbi_exit(70);
}
