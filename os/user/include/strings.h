/* <strings.h>: comparing without case, and the lowest bit of a number. */
#ifndef _STRINGS_H
#define _STRINGS_H
#include <stddef.h>
#include <sys/locale_t.h>
int strcasecmp(const char *a, const char *b);
int strncasecmp(const char *a, const char *b, size_t n);
int ffs(int i);
int ffsl(long i);
int ffsll(long long i);
int strcasecmp_l(const char *a, const char *b, locale_t l);
int strncasecmp_l(const char *a, const char *b, size_t n, locale_t l);
#endif
