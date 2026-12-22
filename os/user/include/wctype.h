/* <wctype.h>: classes of characters, and their case (ADR-0096). */
#ifndef _WCTYPE_H
#define _WCTYPE_H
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
#endif
