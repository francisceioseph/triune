/* <glob.h>: the paths that a pattern matches. */
#ifndef _GLOB_H
#define _GLOB_H
#include <stddef.h>
typedef struct {
    size_t gl_pathc;              /* how many paths there are */
    char **gl_pathv;              /* and the paths, after gl_offs of NULL */
    size_t gl_offs;
} glob_t;
#define GLOB_ERR 1                /* stop at a directory that cannot be read */
#define GLOB_MARK 2               /* a '/' after each directory */
#define GLOB_NOSORT 4
#define GLOB_DOOFFS 8
#define GLOB_NOCHECK 16           /* the pattern itself if nothing matches */
#define GLOB_APPEND 32
#define GLOB_NOESCAPE 64
#define GLOB_NOSPACE 1
#define GLOB_ABORTED 2
#define GLOB_NOMATCH 3
int glob(const char *pattern, int flags, int (*error)(const char *path, int err), glob_t *g);
void globfree(glob_t *g);
#endif
