/* <regex.h>: the regular expressions of POSIX, basic and extended (ADR-0092). */
#ifndef _REGEX_H
#define _REGEX_H
#include <stddef.h>
typedef long regoff_t;
typedef struct {
    size_t re_nsub;               /* how many ( ) there are */
    void *__program;
} regex_t;
typedef struct {
    regoff_t rm_so;               /* where the match begins, or -1 */
    regoff_t rm_eo;               /* and the octet after it */
} regmatch_t;
/* For regcomp. */
#define REG_EXTENDED 1
#define REG_ICASE 2
#define REG_NEWLINE 4             /* . and [^...] leave '\n' out; ^ and $ see lines */
#define REG_NOSUB 8               /* regexec tells only whether there is a match */
/* For regexec. */
#define REG_NOTBOL 1              /* the string does not begin a line */
#define REG_NOTEOL 2
/* What they return: 0, or one of these. */
#define REG_NOMATCH 1
#define REG_BADPAT 2
#define REG_ECOLLATE 3
#define REG_ECTYPE 4
#define REG_EESCAPE 5
#define REG_ESUBREG 6
#define REG_EBRACK 7
#define REG_EPAREN 8
#define REG_EBRACE 9
#define REG_BADBR 10
#define REG_ERANGE 11
#define REG_ESPACE 12
#define REG_BADRPT 13
int regcomp(regex_t *re, const char *pattern, int flags);
int regexec(const regex_t *re, const char *string, size_t n, regmatch_t *match, int flags);
size_t regerror(int code, const regex_t *re, char *buf, size_t size);
void regfree(regex_t *re);
#endif
