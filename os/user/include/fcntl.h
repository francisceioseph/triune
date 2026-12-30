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
#define O_NONBLOCK 2048
#define O_DIRECTORY 65536
#define O_NOFOLLOW 131072
#define O_CLOEXEC 524288
#define O_CLOFORK 16777216
#define O_ACCMODE 3
#define AT_FDCWD (-100)
#define AT_REMOVEDIR 512
#define AT_SYMLINK_NOFOLLOW 256
#define AT_SYMLINK_FOLLOW 1024
#define AT_EACCESS 512
#define F_DUPFD 0
#define F_GETFD 1
#define F_SETFD 2
#define F_GETFL 3
#define F_SETFL 4
#define F_DUPFD_CLOEXEC 1030
#define F_DUPFD_CLOFORK 1031
#define FD_CLOEXEC 1
#define FD_CLOFORK 2
/* Locks on parts of a file, as advice: of the process, or with F_OFD_ of the open file,
   which dup and fork share. */
#define F_GETLK 5
#define F_SETLK 6
#define F_SETLKW 7
#define F_OFD_GETLK 36
#define F_OFD_SETLK 37
#define F_OFD_SETLKW 38
#define F_RDLCK 0
#define F_WRLCK 1
#define F_UNLCK 2
struct flock {
    short l_type;
    short l_whence;
    int l_pid;                    /* who has it; -1 if it is of an open file */
    off_t l_start;
    off_t l_len;                  /* 0: to the end, wherever that is */
};
#define POSIX_FADV_NORMAL 0
#define POSIX_FADV_RANDOM 1
#define POSIX_FADV_SEQUENTIAL 2
#define POSIX_FADV_WILLNEED 3
#define POSIX_FADV_DONTNEED 4
#define POSIX_FADV_NOREUSE 5
int posix_fadvise(int fd, off_t at, off_t n, int advice);
int posix_fallocate(int fd, off_t at, off_t n);
int open(const char *path, int flags, ...);
int openat(int dirfd, const char *path, int flags, ...);
int creat(const char *path, mode_t mode);
int fcntl(int fd, int command, ...);
#endif
