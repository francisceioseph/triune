/* <ftw.h>: walking a tree of files. */
#ifndef _FTW_H
#define _FTW_H
#include <sys/stat.h>
struct FTW { int base, level; };
enum { FTW_F, FTW_D, FTW_DNR, FTW_NS, FTW_SL, FTW_DP, FTW_SLN };
#define FTW_PHYS 1
#define FTW_MOUNT 2
#define FTW_CHDIR 4
#define FTW_DEPTH 8
int nftw(const char *path, int (*f)(const char *path, const struct stat *st, int what, struct FTW *at),
         int files, int flags);
#endif
