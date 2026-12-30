/* locale_l.c: the functions that take a locale. There is one (locale.c), so each does
   what the function without it does. */
#include <ctype.h>
#include <langinfo.h>
#include <libintl.h>
#include <locale.h>
#include <string.h>
#include <strings.h>
#include <time.h>
#include <wchar.h>
#include <wctype.h>
#include "thread.h"

struct __locale {
    int unused;
};
static struct __locale only;

/* A thread that never asked for a locale of its own has the one of the program. */
locale_t uselocale(locale_t l) {
    struct __thread *t = __self();
    locale_t was = t->locale == NULL ? LC_GLOBAL_LOCALE : (locale_t)t->locale;
    if (l != (locale_t)0)
        t->locale = l;
    return was;
}

locale_t newlocale(int mask, const char *name, locale_t base) {
    (void)mask;
    (void)base;
    return setlocale(LC_ALL, name == NULL ? "" : name) == NULL ? (locale_t)0 : &only;
}

locale_t duplocale(locale_t l) {
    (void)l;
    return &only;
}

void freelocale(locale_t l) {
    (void)l;
}

const char *getlocalename_l(int category, locale_t l) {
    (void)category;
    (void)l;
    return "C";
}

#define ONE(type, name, a) \
    type name##_l(a x, locale_t l) { \
        (void)l; \
        return name(x); \
    }
ONE(int, isalnum, int)
ONE(int, isalpha, int)
ONE(int, isblank, int)
ONE(int, iscntrl, int)
ONE(int, isdigit, int)
ONE(int, isgraph, int)
ONE(int, islower, int)
ONE(int, isprint, int)
ONE(int, ispunct, int)
ONE(int, isspace, int)
ONE(int, isupper, int)
ONE(int, isxdigit, int)
ONE(int, toupper, int)
ONE(int, tolower, int)
ONE(int, iswalnum, wint_t)
ONE(int, iswalpha, wint_t)
ONE(int, iswblank, wint_t)
ONE(int, iswcntrl, wint_t)
ONE(int, iswdigit, wint_t)
ONE(int, iswgraph, wint_t)
ONE(int, iswlower, wint_t)
ONE(int, iswprint, wint_t)
ONE(int, iswpunct, wint_t)
ONE(int, iswspace, wint_t)
ONE(int, iswupper, wint_t)
ONE(int, iswxdigit, wint_t)
ONE(wint_t, towlower, wint_t)
ONE(wint_t, towupper, wint_t)
ONE(wctype_t, wctype, const char *)
ONE(wctrans_t, wctrans, const char *)
ONE(char *, strerror, int)
ONE(char *, nl_langinfo, nl_item)

int iswctype_l(wint_t c, wctype_t class, locale_t l) {
    (void)l;
    return iswctype(c, class);
}

wint_t towctrans_l(wint_t c, wctrans_t change, locale_t l) {
    (void)l;
    return towctrans(c, change);
}

int strcoll_l(const char *a, const char *b, locale_t l) {
    (void)l;
    return strcoll(a, b);
}

size_t strxfrm_l(char *dst, const char *src, size_t n, locale_t l) {
    (void)l;
    return strxfrm(dst, src, n);
}

int strcasecmp_l(const char *a, const char *b, locale_t l) {
    (void)l;
    return strcasecmp(a, b);
}

int strncasecmp_l(const char *a, const char *b, size_t n, locale_t l) {
    (void)l;
    return strncasecmp(a, b, n);
}

int wcscasecmp_l(const wchar_t *a, const wchar_t *b, locale_t l) {
    (void)l;
    return wcscasecmp(a, b);
}

int wcsncasecmp_l(const wchar_t *a, const wchar_t *b, size_t n, locale_t l) {
    (void)l;
    return wcsncasecmp(a, b, n);
}

int wcscoll_l(const wchar_t *a, const wchar_t *b, locale_t l) {
    (void)l;
    return wcscoll(a, b);
}

size_t wcsxfrm_l(wchar_t *to, const wchar_t *from, size_t n, locale_t l) {
    (void)l;
    return wcsxfrm(to, from, n);
}

size_t strftime_l(char *s, size_t max, const char *format, const struct tm *tm, locale_t l) {
    (void)l;
    return strftime(s, max, format, tm);
}

/* Messages: those of the program itself. */
char *dcngettext(const char *domain, const char *one, const char *many, unsigned long n,
                 int category) {
    (void)domain;
    (void)category;
    return (char *)(n == 1 ? one : many);
}

char *dcgettext(const char *domain, const char *s, int category) {
    return dcngettext(domain, s, s, 1, category);
}

char *gettext(const char *s) {
    return dcgettext(NULL, s, LC_MESSAGES);
}

char *dgettext(const char *domain, const char *s) {
    return dcgettext(domain, s, LC_MESSAGES);
}

char *dngettext(const char *domain, const char *one, const char *many, unsigned long n) {
    return dcngettext(domain, one, many, n, LC_MESSAGES);
}

char *ngettext(const char *one, const char *many, unsigned long n) {
    return dngettext(NULL, one, many, n);
}

ONE(char *, gettext, const char *)

char *dgettext_l(const char *domain, const char *s, locale_t l) {
    (void)l;
    return dgettext(domain, s);
}

char *dcgettext_l(const char *domain, const char *s, int category, locale_t l) {
    (void)l;
    return dcgettext(domain, s, category);
}

char *ngettext_l(const char *one, const char *many, unsigned long n, locale_t l) {
    (void)l;
    return ngettext(one, many, n);
}

char *dngettext_l(const char *domain, const char *one, const char *many, unsigned long n, locale_t l) {
    (void)l;
    return dngettext(domain, one, many, n);
}

char *dcngettext_l(const char *domain, const char *one, const char *many, unsigned long n, int category, locale_t l) {
    (void)l;
    return dcngettext(domain, one, many, n, category);
}

/* The names are kept for programs that ask for them again. */
char *textdomain(const char *domain) {
    static char now[NL_TEXTMAX / 8] = "messages";
    if (domain != NULL)
        strlcpy(now, *domain == 0 ? "messages" : domain, sizeof now);
    return now;
}

char *bindtextdomain(const char *domain, const char *path) {
    static char now[NL_TEXTMAX / 8] = "/usr/share/locale";
    if (domain == NULL || *domain == 0)
        return NULL;
    if (path != NULL)
        strlcpy(now, path, sizeof now);
    return now;
}

/* What it gives is in UTF-8 whatever is asked. */
char *bind_textdomain_codeset(const char *domain, const char *codes) {
    return domain == NULL || *domain == 0 || codes == NULL ? NULL : "UTF-8";
}
