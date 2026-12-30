/* ftw.c: <ftw.h>. */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <ftw.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

/* The directories that a walk is in, so that a link to one of them does not make it
   go round for ever. */
struct above {
    ino_t ino;
    const struct above *next;
};

struct walk {
    int (*f)(const char *, const struct stat *, int, struct FTW *);
    int flags;
    char path[PATH_MAX];
};

static int visit(struct walk *w, size_t n, int base, int level, const struct above *above) {
    struct stat st;
    struct FTW at = {base, level};
    const char *name = w->flags & FTW_CHDIR && level > 0 ? w->path + base : w->path;
    int what = FTW_F;
    if ((w->flags & FTW_PHYS ? lstat(name, &st) : stat(name, &st)) < 0) {
        if (errno != EACCES && errno != ENOENT && errno != ELOOP)
            return -1;
        what = lstat(name, &st) == 0 && S_ISLNK(st.st_mode) ? FTW_SLN : FTW_NS;
    } else if (S_ISLNK(st.st_mode)) {
        what = FTW_SL;
    }
    if (what != FTW_F || !S_ISDIR(st.st_mode))
        return w->f(w->path, &st, what, &at);
    for (const struct above *a = above; a != NULL; a = a->next) {
        if (a->ino == st.st_ino)
            return 0;
    }
    DIR *d = opendir(name);
    if (d == NULL)
        return errno == EACCES ? w->f(w->path, &st, FTW_DNR, &at) : -1;
    int r = w->flags & FTW_DEPTH ? 0 : w->f(w->path, &st, FTW_D, &at);
    /* The names first: one descriptor for each level would soon be too many. */
    char *names = NULL;
    size_t used = 0, size = 0;
    for (struct dirent *e; r == 0 && (e = readdir(d)) != NULL;) {
        size_t m = strlen(e->d_name) + 1;
        if (strcmp(e->d_name, ".") == 0 || strcmp(e->d_name, "..") == 0)
            continue;
        if (used + m > size) {
            size = 2 * size + m + 200;
            char *more = realloc(names, size);
            if (more == NULL) {
                r = -1;
                break;
            }
            names = more;
        }
        memcpy(names + used, e->d_name, m);
        used += m;
    }
    closedir(d);
    int back = -1;
    if (r == 0 && w->flags & FTW_CHDIR) {
        back = open(".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
        if (back < 0 || chdir(name) < 0)
            r = -1;
    }
    struct above here = {st.st_ino, above};
    size_t slash = n > 0 && w->path[n - 1] == '/' ? n : n + 1;
    for (size_t i = 0; r == 0 && i < used; i += strlen(names + i) + 1) {
        size_t m = strlen(names + i);
        if (slash + m >= PATH_MAX) {
            errno = ENAMETOOLONG;
            r = -1;
            break;
        }
        w->path[n] = '/';
        memcpy(w->path + slash, names + i, m + 1);
        r = visit(w, slash + m, (int)slash, level + 1, &here);
    }
    w->path[n] = 0;
    free(names);
    if (back >= 0) {
        if (fchdir(back) < 0)
            r = -1;
        close(back);
    }
    return r == 0 && w->flags & FTW_DEPTH ? w->f(w->path, &st, FTW_DP, &at) : r;
}

/* It opens at most two files at once, whatever files is. There is one file system, so
   FTW_MOUNT changes nothing. */
int nftw(const char *path, int (*f)(const char *, const struct stat *, int, struct FTW *),
         int files, int flags) {
    (void)files;
    size_t n = strlen(path);
    if (n == 0 || n >= PATH_MAX) {
        errno = n == 0 ? ENOENT : ENAMETOOLONG;
        return -1;
    }
    struct walk *w = malloc(sizeof *w);
    if (w == NULL)
        return -1;
    w->f = f;
    w->flags = flags;
    strcpy(w->path, path);
    while (n > 1 && w->path[n - 1] == '/')
        w->path[--n] = 0;
    char *slash = strrchr(w->path, '/');
    int r = visit(w, n, slash == NULL || n == 1 ? 0 : (int)(slash - w->path) + 1, 0, NULL);
    free(w);
    return r;
}
