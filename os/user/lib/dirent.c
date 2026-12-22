/* dirent.c: reading directories through getdents64 (os/interface.md). */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

long __getdents(int fd, void *buf, size_t n);

struct DIR {
    int fd;
    int pos, len;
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
    fcntl(fd, F_SETFD, FD_CLOEXEC);
    return d;
}

void rewinddir(DIR *d) {
    lseek(d->fd, 0, SEEK_SET);
    d->pos = 0;
    d->len = 0;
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
