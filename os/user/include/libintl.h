/* <libintl.h>: messages in the language of the locale. There is one locale, whose
   messages are those of the program, so there are no files of others. */
#ifndef _LIBINTL_H
#define _LIBINTL_H
#include <sys/locale_t.h>
char *gettext(const char *s);
char *dgettext(const char *domain, const char *s);
char *dcgettext(const char *domain, const char *s, int category);
char *ngettext(const char *one, const char *many, unsigned long n);
char *dngettext(const char *domain, const char *one, const char *many, unsigned long n);
char *dcngettext(const char *domain, const char *one, const char *many, unsigned long n, int category);
char *gettext_l(const char *s, locale_t l);
char *dgettext_l(const char *domain, const char *s, locale_t l);
char *dcgettext_l(const char *domain, const char *s, int category, locale_t l);
char *ngettext_l(const char *one, const char *many, unsigned long n, locale_t l);
char *dngettext_l(const char *domain, const char *one, const char *many, unsigned long n, locale_t l);
char *dcngettext_l(const char *domain, const char *one, const char *many, unsigned long n,
                   int category, locale_t l);
char *textdomain(const char *domain);
char *bindtextdomain(const char *domain, const char *path);
char *bind_textdomain_codeset(const char *domain, const char *codes);
#endif
