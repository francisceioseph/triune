/* real.h: what the C library shares about floating point (ADR-0095). It is
   no header for programs. */
#ifndef _REAL_H
#define _REAL_H

/* A double and its bits: a sign, 11 of the exponent, 52 of the fraction. */
union real {
    double d;
    unsigned long u;
};
union real32 {
    float f;
    unsigned u;
};

/* The most digits that __digits writes. */
#define REAL_DIGITS 800

/* Every decimal digit of v, which is finite and not below 0, without zeros
   at either end. The first *point of them are before the decimal point.
   Returns how many there are: none for 0. */
int __digits(double v, char *digits, int *point);

/* Rounds n digits to the first `keep`, half to even; returns how many are
   left. */
int __round_digits(char *digits, int n, int *point, int keep);

/* The value nearest to m * 2^e with `bits` bits, 53 or 24, which has the
   exponents of a double or a float. Bit 0 of m also stands for any others
   below it. Sets errno if the value is too large, or too small to be exact. */
double __nearest(unsigned long m, int e, int bits);

/* strtod for a type of `bits` bits. */
double __parse_real(const char *s, char **end, int bits);

#endif
