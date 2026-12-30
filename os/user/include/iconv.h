/* <iconv.h>: text from one code to another. The codes are UTF-8, UTF-16 and UTF-32,
   alone or with LE or BE, ISO-8859-1 and US-ASCII. Alone, UTF-16 and UTF-32 are of
   the most significant octet first, unless what is read starts with a mark that says
   otherwise. */
#ifndef _ICONV_H
#define _ICONV_H
#include <stddef.h>
typedef struct __iconv *iconv_t;
iconv_t iconv_open(const char *to, const char *from);
size_t iconv(iconv_t c, char **in, size_t *in_left, char **out, size_t *out_left);
int iconv_close(iconv_t c);
#endif
