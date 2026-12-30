/* dirent.c: reading directories through getdents64 (os/interface.md). */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

long __getdents(int fd, void *buf, size_t n);

struct DIR {
    int fd;
    int pos, len;
    long at;                      /* where the next entry is, for telldir */
    unsigned char buf[1024];
    struct dirent ent;
};

DIR *opendir(const char *path) {
    int fd = open(path, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    if (fd < 0)
        return NULL;
    DIR *d = fdopendir(fd);
    if (d == NULL)
        close(fd);
    return d;
}

/* From here on, fd is the stream's. */
DIR *fdopendir(int fd) {
    struct stat st;
    if (fstat(fd, &st) < 0)
        return NULL;
    if (!S_ISDIR(st.st_mode)) {
        errno = ENOTDIR;
        return NULL;
    }
    DIR *d = malloc(sizeof(DIR));
    if (d == NULL)
        return NULL;
    d->fd = fd;
    d->pos = 0;
    d->len = 0;
    d->at = 0;
    fcntl(fd, F_SETFD, FD_CLOEXEC);
    return d;
}

void rewinddir(DIR *d) {
    seekdir(d, 0);
}

long telldir(DIR *d) {
    return d->at;
}

void seekdir(DIR *d, long at) {
    lseek(d->fd, at, SEEK_SET);
    d->pos = 0;
    d->len = 0;
    d->at = at;
}

int dirfd(DIR *d) {
    return d->fd;
}

/* Reads n octets at p as an unsigned little-endian number. */
static unsigned long octets(const unsigned char *p, int n) {
    unsigned long v = 0;
    for (int i = n - 1; i >= 0; i--)
        v = v * 256 + p[i];
    return v;
}

struct dirent *readdir(DIR *d) {
    if (d->pos >= d->len) {
        long n = __getdents(d->fd, d->buf, sizeof d->buf);
        if (n <= 0)
            return NULL;
        d->pos = 0;
        d->len = (int)n;
    }
    const unsigned char *r = d->buf + d->pos;
    d->ent.d_ino = octets(r, 8);
    d->at = (long)octets(r + 8, 8);
    int reclen = (int)octets(r + 16, 2);
    d->ent.d_type = r[18];
    int i = 0;
    while (r[19 + i] != 0 && i < 255) {
        d->ent.d_name[i] = (char)r[19 + i];
        i++;
    }
    d->ent.d_name[i] = 0;
    d->pos += reclen;
    return &d->ent;
}

int closedir(DIR *d) {
    int r = close(d->fd);
    free(d);
    return r;
}

int readdir_r(DIR *d, struct dirent *entry, struct dirent **result) {
    int before = errno;
    errno = 0;
    struct dirent *e = readdir(d);
    int err = errno;
    errno = before;
    if (e != NULL)
        *entry = *e;
    *result = e == NULL ? NULL : entry;
    return err;
}

/* The entries as the kernel gives them have the place of the next one, which struct
   posix_dent has not: each moves down by eight octets. */
ssize_t posix_getdents(int fd, void *buf, size_t n, int flags) {
    if (flags != 0) {
        errno = EINVAL;
        return -1;
    }
    long got = __getdents(fd, buf, n);
    unsigned char *from = buf, *to = buf;
    for (long i = 0; i < got;) {
        int length = (int)octets(from + i + 16, 2);
        struct posix_dent *e = (struct posix_dent *)to;
        unsigned char type = from[i + 18];
        size_t name = strlen((char *)from + i + 19) + 1;
        e->d_ino = octets(from + i, 8);
        e->d_type = type;
        memmove(e->d_name, from + i + 19, name);
        e->d_reclen = (unsigned short)((offsetof(struct posix_dent, d_name) + name + 7) / 8 * 8);
        to += e->d_reclen;
        i += length;
    }
    return got < 0 ? -1 : (ssize_t)(to - (unsigned char *)buf);
}

int alphasort(const struct dirent **a, const struct dirent **b) {
    return strcoll((*a)->d_name, (*b)->d_name);
}

int scandir(const char *path, struct dirent ***list, int (*keep)(const struct dirent *),
            int (*order)(const struct dirent **, const struct dirent **)) {
    DIR *d = opendir(path);
    if (d == NULL)
        return -1;
    struct dirent **all = NULL;
    int n = 0, size = 0, err = 0;
    int before = errno;
    errno = 0;
    for (struct dirent *e; (e = readdir(d)) != NULL;) {
        if (keep != NULL && !keep(e))
            continue;
        if (n == size) {
            size = 2 * size + 20;
            struct dirent **more = realloc(all, (size_t)size * sizeof *all);
            if (more == NULL)
                break;
            all = more;
        }
        size_t octets = offsetof(struct dirent, d_name) + strlen(e->d_name) + 1;
        all[n] = malloc(octets);
        if (all[n] == NULL)
            break;
        memcpy(all[n++], e, octets);
        errno = 0;
    }
    err = errno;
    closedir(d);
    if (err != 0) {
        while (n > 0)
            free(all[--n]);
        free(all);
        errno = err;
        return -1;
    }
    errno = before;
    if (order != NULL && n > 1)
        qsort(all, (size_t)n, sizeof *all, (int (*)(const void *, const void *))order);
    *list = all != NULL ? all : malloc(1);
    return n;
}
