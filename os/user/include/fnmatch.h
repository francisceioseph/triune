/* <fnmatch.h>: whether a string matches a pattern of the shell. */
#ifndef _FNMATCH_H
#define _FNMATCH_H
#define FNM_NOMATCH 1
#define FNM_PATHNAME 1
#define FNM_NOESCAPE 2
#define FNM_PERIOD 4
/* 0 if string matches pattern, else FNM_NOMATCH. *, ? and [...] match a '/'
   only without FNM_PATHNAME, and a '.' that begins the string, or with
   FNM_PATHNAME a part of the path, only without FNM_PERIOD. */
int fnmatch(const char *pattern, const char *string, int flags);
#define FNM_CASEFOLD 16           /* letters match whatever their case */
#define FNM_IGNORECASE FNM_CASEFOLD
#endif
