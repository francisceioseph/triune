/* glob.c: the paths that a pattern matches, a part between '/' at a time. */
#include <dirent.h>
#include <errno.h>
#include <fnmatch.h>
#include <glob.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

struct search {
    glob_t *g;
    int flags;
    int (*error)(const char *path, int err);
    char path[PATH_MAX];
};

static int add(glob_t *g, const char *path, const char *mark) {
    char **all = realloc(g->gl_pathv, (g->gl_offs + g->gl_pathc + 2) * sizeof(char *));
    if (all == NULL)
        return GLOB_NOSPACE;
    g->gl_pathv = all;
    char *copy = malloc(strlen(path) + strlen(mark) + 1);
    if (copy == NULL)
        return GLOB_NOSPACE;
    strcpy(stpcpy(copy, path), mark);
    all[g->gl_offs + g->gl_pathc++] = copy;
    all[g->gl_offs + g->gl_pathc] = NULL;
    return 0;
}

/* Continues s->path, of n octets, with what rest matches. */
static int search(struct search *s, size_t n, const char *rest) {
    while (*rest == '/') {
        if (n + 1 >= sizeof s->path)
            return 0;
        s->path[n++] = *rest++;
    }
    s->path[n] = 0;
    size_t len = strcspn(rest, "/");
    if (len == 0) {
        struct stat st;
        if (n == 0 || lstat(s->path, &st) < 0)
            return 0;
        int directory = (s->flags & GLOB_MARK) && s->path[n - 1] != '/' && stat(s->path, &st) == 0
            && S_ISDIR(st.st_mode);
        return add(s->g, s->path, directory ? "/" : "");
    }
    char *part = strndup(rest, len);
    if (part == NULL)
        return GLOB_NOSPACE;
    int err = 0;
    if (strpbrk(part, "*?[") == NULL) {
        /* No directory needs to be read. */
        size_t m = n;
        for (const char *p = part; *p != 0 && m + 1 < sizeof s->path; p++) {
            if (*p == '\\' && p[1] != 0 && !(s->flags & GLOB_NOESCAPE))
                p++;
            s->path[m++] = *p;
        }
        s->path[m] = 0;
        err = search(s, m, rest + len);
        free(part);
        return err;
    }
    DIR *d = opendir(n == 0 ? "." : s->path);
    if (d == NULL) {
        int stop = errno != ENOENT && errno != ENOTDIR
            && ((s->error != NULL && s->error(s->path, errno) != 0) || (s->flags & GLOB_ERR));
        free(part);
        return stop ? GLOB_ABORTED : 0;
    }
    int flags = FNM_PERIOD | (s->flags & GLOB_NOESCAPE ? FNM_NOESCAPE : 0);
    struct dirent *e;
    while (err == 0 && (e = readdir(d)) != NULL) {
        size_t m = strlen(e->d_name);
        if (n + m >= sizeof s->path || fnmatch(part, e->d_name, flags) != 0)
            continue;
        strcpy(s->path + n, e->d_name);
        err = search(s, n + m, rest + len);
    }
    closedir(d);
    free(part);
    return err;
}

static int by_octets(const void *a, const void *b) {
    return strcmp(*(char *const *)a, *(char *const *)b);
}

int glob(const char *pattern, int flags, int (*error)(const char *path, int err), glob_t *g) {
    if (!(flags & GLOB_DOOFFS))
        g->gl_offs = 0;
    if (!(flags & GLOB_APPEND)) {
        g->gl_pathc = 0;
        g->gl_pathv = calloc(g->gl_offs + 1, sizeof(char *));
        if (g->gl_pathv == NULL)
            return GLOB_NOSPACE;
    }
    size_t before = g->gl_pathc;
    struct search s;
    s.g = g;
    s.flags = flags;
    s.error = error;
    int err = search(&s, 0, pattern);
    if (err != 0)
        return err;
    if (g->gl_pathc == before)
        return flags & GLOB_NOCHECK ? add(g, pattern, "") : GLOB_NOMATCH;
    if (!(flags & GLOB_NOSORT))
        qsort(g->gl_pathv + g->gl_offs + before, g->gl_pathc - before, sizeof(char *), by_octets);
    return 0;
}

void globfree(glob_t *g) {
    if (g->gl_pathv != NULL) {
        for (size_t i = 0; i < g->gl_pathc; i++)
            free(g->gl_pathv[g->gl_offs + i]);
    }
    free(g->gl_pathv);
    g->gl_pathv = NULL;
    g->gl_pathc = 0;
}
