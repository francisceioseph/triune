/* <fcntl.h> */
#ifndef _FCNTL_H
#define _FCNTL_H
#include <sys/types.h>
#define O_RDONLY 0
#define O_WRONLY 1
#define O_RDWR 2
#define O_CREAT 64
#define O_EXCL 128
#define O_NOCTTY 256
#define O_TRUNC 512
#define O_APPEND 1024
#define O_DIRECTORY 65536
#define O_NOFOLLOW 131072
#define O_CLOEXEC 524288
#define AT_FDCWD (-100)
#define AT_REMOVEDIR 512
#define AT_SYMLINK_NOFOLLOW 256
#define AT_SYMLINK_FOLLOW 1024
int open(const char *path, int flags, ...);
int creat(const char *path, mode_t mode);
#endif
