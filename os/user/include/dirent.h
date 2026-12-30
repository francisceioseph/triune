/* <dirent.h> */
#ifndef _DIRENT_H
#define _DIRENT_H
#include <sys/types.h>
#define DT_CHR 2
#define DT_DIR 4
#define DT_REG 8
#define DT_LNK 10
#define DT_SOCK 12
#define DT_FIFO 1
#define DT_UNKNOWN 0
struct dirent {
    ino_t d_ino;
    unsigned char d_type;
    char d_name[256];
};
typedef struct DIR DIR;
DIR *opendir(const char *path);
struct dirent *readdir(DIR *d);
DIR *fdopendir(int fd);
void rewinddir(DIR *d);
int dirfd(DIR *d);
int closedir(DIR *d);
struct posix_dent {
    ino_t d_ino;
    unsigned short d_reclen;
    unsigned char d_type;
    char d_name[];
};
ssize_t posix_getdents(int fd, void *buf, size_t n, int flags);
int readdir_r(DIR *d, struct dirent *entry, struct dirent **result);
long telldir(DIR *d);
void seekdir(DIR *d, long at);
int alphasort(const struct dirent **a, const struct dirent **b);
int scandir(const char *path, struct dirent ***list, int (*keep)(const struct dirent *),
            int (*order)(const struct dirent **, const struct dirent **));
#endif
