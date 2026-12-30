/* wide.h: what stdio.c has for wchar.c. */
#include <stdarg.h>
#include <stdio.h>
#include <wchar.h>
/* As vsnprintf; but the widths, and the precision of a string, are numbers of
   characters, as wprintf has them. */
int __wide_format(char *s, size_t n, const char *fmt, va_list ap);
void __set_error(FILE *f);
/* vfwscanf, or vswscanf if f is NULL. */
int __scan_wide(const wchar_t *s, FILE *f, const wchar_t *fmt, va_list ap);
