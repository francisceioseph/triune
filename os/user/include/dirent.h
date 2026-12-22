/* <dirent.h> */
#ifndef _DIRENT_H
#define _DIRENT_H
#include <sys/types.h>
#define DT_CHR 2
#define DT_DIR 4
#define DT_REG 8
#define DT_LNK 10
#define DT_SOCK 12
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
#endif
