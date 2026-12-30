/* <uchar.h>: characters of UTF-16 and UTF-32 (C11 §7.28). */
#ifndef _UCHAR_H
#define _UCHAR_H
#include <wchar.h>
typedef unsigned short char16_t;
typedef unsigned int char32_t;
size_t mbrtoc16(char16_t *to, const char *s, size_t n, mbstate_t *state);
size_t c16rtomb(char *s, char16_t c, mbstate_t *state);
size_t mbrtoc32(char32_t *to, const char *s, size_t n, mbstate_t *state);
size_t c32rtomb(char *s, char32_t c, mbstate_t *state);
#endif
