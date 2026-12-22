/* wide.h: what stdio.c has for wchar.c. */
#include <stdarg.h>
#include <stdio.h>
/* As vsnprintf; but the widths, and the precision of a string, are numbers of
   characters, as wprintf has them. */
int __wide_format(char *s, size_t n, const char *fmt, va_list ap);
void __set_error(FILE *f);
