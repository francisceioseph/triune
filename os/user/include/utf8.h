/* <utf8.h>: text as Triune OS keeps it, UTF-8 (ADR-0096). C has none of this:
   the functions of <wchar.h> stop at an octet that is of no character, and a
   program that shows or edits any file must not. Here such an octet is a
   character of its own, U+DC80 to U+DCFF, which no text has, and goes back to
   be that octet. */
#ifndef _UTF8_H
#define _UTF8_H
/* The first character of the n octets at s, in *c; returns how many octets it
   has, at least 1. n MUST be at least 1. */
int utf8_get(const char *s, int n, int *c);
/* Writes c at s, at most 4 octets, and returns how many. */
int utf8_put(char *s, int c);
/* Where the character ends that begins at octet i of the n at s, and where the
   one begins that ends there: i itself at the end, or the start. */
int utf8_after(const char *s, int n, int i);
int utf8_before(const char *s, int i);
/* How many characters the n octets at s are, and how many octets the first k
   characters of them have. */
int utf8_count(const char *s, int n);
int utf8_offset(const char *s, int n, int k);
/* How many columns of a terminal the n octets at s take, and one character: 0,
   1 or 2. A control character takes 1. */
int utf8_columns(const char *s, int n);
int utf8_width(int c);
#endif
