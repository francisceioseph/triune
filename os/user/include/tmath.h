/* <tmath.h>: real numbers in balanced ternary (ADR-0104), beside <math.h>. */
#ifndef _TMATH_H
#define _TMATH_H

#include <stddef.h>

/* As many decimal digits always give a number back. */
#define TFLT_DECIMAL_DIG 12
#define TDBL_DECIMAL_DIG 23

#define TINFINITY (1.0t / 0.0t)
#define TNAN (0.0t / 0.0t)

int tisnan(__tdouble x);

/* The square root, and a * b + c, each cut once from the exact result. */
__tdouble tsqrt(__tdouble x);
__tfloat tsqrtf(__tfloat x);
__tdouble tfma(__tdouble a, __tdouble b, __tdouble c);
__tfloat tfmaf(__tfloat a, __tfloat b, __tfloat c);

/* Write x to s, of n characters, and return how long the whole text is, as
   snprintf does. The text is like that of %g: `digits` digits, at most 2400,
   rounded from the exact value, without zeros at the end. With 0 for `digits`
   they are the fewest that give the number back. */
int strfromtd(char *s, size_t n, int digits, __tdouble x);
int strfromtf(char *s, size_t n, int digits, __tfloat x);

/* Writes x in balanced ternary, exactly: 0t1.T, or 0t1.Tp-30. */
int strtrits(char *s, size_t n, __tdouble x);

/* Read a number as strtod does, in decimal or, after 0t, in balanced ternary.
   The exact value is cut once. A digit beyond the 2400th, or one below 10^-4800,
   counts only as something more than 0. errno is ERANGE if the result is no
   number, or 0 and the text is not. */
__tdouble strtotd(const char *s, char **end);
__tfloat strtotf(const char *s, char **end);

#endif
