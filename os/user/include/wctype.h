/* <wctype.h>: classes of characters, and their case (ADR-0096). */
#ifndef _WCTYPE_H
#define _WCTYPE_H
#include <sys/locale_t.h>
typedef int wint_t;
typedef int wctype_t;
typedef int wctrans_t;
#ifndef WEOF
#define WEOF (-1)
#endif
int iswalnum(wint_t c);
int iswalpha(wint_t c);
int iswblank(wint_t c);
int iswcntrl(wint_t c);
int iswdigit(wint_t c);
int iswgraph(wint_t c);
int iswlower(wint_t c);
int iswprint(wint_t c);
int iswpunct(wint_t c);
int iswspace(wint_t c);
int iswupper(wint_t c);
int iswxdigit(wint_t c);
/* The class of a name such as "alpha", or 0. */
wctype_t wctype(const char *name);
int iswctype(wint_t c, wctype_t class);
wint_t towlower(wint_t c);
wint_t towupper(wint_t c);
wctrans_t wctrans(const char *name);
wint_t towctrans(wint_t c, wctrans_t change);
int iswalnum_l(wint_t c, locale_t l);
int iswalpha_l(wint_t c, locale_t l);
int iswblank_l(wint_t c, locale_t l);
int iswcntrl_l(wint_t c, locale_t l);
int iswdigit_l(wint_t c, locale_t l);
int iswgraph_l(wint_t c, locale_t l);
int iswlower_l(wint_t c, locale_t l);
int iswprint_l(wint_t c, locale_t l);
int iswpunct_l(wint_t c, locale_t l);
int iswspace_l(wint_t c, locale_t l);
int iswupper_l(wint_t c, locale_t l);
int iswxdigit_l(wint_t c, locale_t l);
wctype_t wctype_l(const char *name, locale_t l);
int iswctype_l(wint_t c, wctype_t class, locale_t l);
wint_t towlower_l(wint_t c, locale_t l);
wint_t towupper_l(wint_t c, locale_t l);
wctrans_t wctrans_l(const char *name, locale_t l);
wint_t towctrans_l(wint_t c, wctrans_t change, locale_t l);
#endif
