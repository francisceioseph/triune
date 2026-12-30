/* <unistd.h> */
#ifndef _UNISTD_H
#define _UNISTD_H
#include <sys/types.h>
#define STDIN_FILENO 0
#define STDOUT_FILENO 1
#define STDERR_FILENO 2
#define SEEK_SET 0
#define SEEK_CUR 1
#define SEEK_END 2
extern char **environ;
ssize_t read(int fd, void *buf, size_t n);
ssize_t write(int fd, const void *buf, size_t n);
int close(int fd);
off_t lseek(int fd, off_t off, int whence);
int dup(int fd);
int dup2(int fd, int to);
int dup3(int fd, int to, int flags);
int pipe(int fds[2]);
int pipe2(int fds[2], int flags);
pid_t fork(void);
int execve(const char *path, char *const argv[], char *const envp[]);
int execv(const char *path, char *const argv[]);
int execvp(const char *file, char *const argv[]);
int execl(const char *path, const char *arg, ...);
int execlp(const char *file, const char *arg, ...);
int execle(const char *path, const char *arg, ...);
_Noreturn void _exit(int status);
pid_t getpid(void);
pid_t getppid(void);
int chdir(const char *path);
int fchdir(int fd);
char *getcwd(char *buf, size_t size);
int unlink(const char *path);
int unlinkat(int dirfd, const char *path, int flags);
int rmdir(const char *path);
int link(const char *old, const char *new);
int linkat(int olddir, const char *old, int newdir, const char *new, int flags);
#define F_OK 0
#define X_OK 1
#define W_OK 2
#define R_OK 4
int access(const char *path, int mode);
int faccessat(int dirfd, const char *path, int mode, int flags);
int ftruncate(int fd, off_t length);
int symlink(const char *target, const char *path);
int symlinkat(const char *target, int dirfd, const char *path);
ssize_t readlink(const char *path, char *buf, size_t n);
ssize_t readlinkat(int dirfd, const char *path, char *buf, size_t n);
int chown(const char *path, uid_t uid, gid_t gid);
int lchown(const char *path, uid_t uid, gid_t gid);
int fchown(int fd, uid_t uid, gid_t gid);
int fchownat(int dirfd, const char *path, uid_t uid, gid_t gid, int flags);
uid_t getuid(void);
uid_t geteuid(void);
gid_t getgid(void);
gid_t getegid(void);
int setuid(uid_t uid);
int setgid(gid_t gid);
int seteuid(uid_t uid);
int setegid(gid_t gid);
int setreuid(uid_t real, uid_t effective);
int setregid(gid_t real, gid_t effective);
int vhangup(void);                    /* only for login (ADR-0125) */
int getgroups(int size, gid_t *list);
int fsync(int fd);
int fdatasync(int fd);
void sync(void);
int truncate(const char *path, off_t length);
void *sbrk(long inc);
int brk(void *addr);
int getpagesize(void);
/* What the system has, or -1 for what it has not or has no limit of. */
#define _POSIX_VERSION 200809l
enum {
    _SC_ARG_MAX, _SC_CHILD_MAX, _SC_CLK_TCK, _SC_NGROUPS_MAX, _SC_OPEN_MAX, _SC_STREAM_MAX,
    _SC_TZNAME_MAX, _SC_JOB_CONTROL, _SC_SAVED_IDS, _SC_VERSION, _SC_PAGESIZE, _SC_FSYNC,
    _SC_MAPPED_FILES, _SC_MEMORY_PROTECTION, _SC_MONOTONIC_CLOCK, _SC_SPAWN, _SC_SHELL,
    _SC_REGEXP, _SC_THREADS, _SC_REALTIME_SIGNALS, _SC_SEMAPHORES, _SC_2_VERSION, _SC_LINE_MAX,
    _SC_HOST_NAME_MAX, _SC_LOGIN_NAME_MAX, _SC_TTY_NAME_MAX, _SC_SYMLOOP_MAX,
    _SC_GETPW_R_SIZE_MAX, _SC_GETGR_R_SIZE_MAX, _SC_NPROCESSORS_CONF, _SC_NPROCESSORS_ONLN,
    _SC_PHYS_PAGES, _SC_AVPHYS_PAGES
};
#define _SC_PAGE_SIZE _SC_PAGESIZE
enum {
    _PC_LINK_MAX, _PC_MAX_CANON, _PC_MAX_INPUT, _PC_NAME_MAX, _PC_PATH_MAX, _PC_PIPE_BUF,
    _PC_CHOWN_RESTRICTED, _PC_NO_TRUNC, _PC_VDISABLE, _PC_FILESIZEBITS, _PC_SYMLINK_MAX,
    _PC_2_SYMLINKS, _PC_SYNC_IO
};
#define _POSIX_VDISABLE 0
long sysconf(int name);
long pathconf(const char *path, int name);
long fpathconf(int fd, int name);
int isatty(int fd);
char *ttyname(int fd);
char *getpass(const char *prompt);
char *crypt(const char *key, const char *setting);
int sched_yield(void);
int nice(int more);
unsigned int sleep(unsigned int seconds);
unsigned int alarm(unsigned int seconds);
int pause(void);
int setpgid(pid_t pid, pid_t pgid);
pid_t getpgid(pid_t pid);
pid_t getpgrp(void);
pid_t setsid(void);
pid_t getsid(pid_t pid);
pid_t tcgetpgrp(int fd);
int tcsetpgrp(int fd, pid_t pgid);
extern char *optarg;
extern int optind, opterr, optopt;
int getopt(int argc, char *const argv[], const char *options);
/* As fork, but for a signal handler: it calls nothing of pthread_atfork. */
pid_t _Fork(void);
ssize_t pread(int fd, void *buf, size_t n, off_t at);
ssize_t pwrite(int fd, const void *buf, size_t n, off_t at);
#define POSIX_CLOSE_RESTART 1
int posix_close(int fd, int flags);
void swab(const void *from, void *to, ssize_t n);
int gethostname(char *name, size_t n);
long gethostid(void);
char *getlogin(void);
int getlogin_r(char *name, size_t n);
int ttyname_r(int fd, char *name, size_t n);
int getresuid(uid_t *real, uid_t *effective, uid_t *saved);
int getresgid(gid_t *real, gid_t *effective, gid_t *saved);
#define _CS_PATH 0
size_t confstr(int name, char *buf, size_t n);
/* The part of a file after the descriptor's place, n octets or all for 0, for one
   process at a time. */
#define F_ULOCK 0
#define F_LOCK 1
#define F_TLOCK 2
#define F_TEST 3
int lockf(int fd, int what, off_t n);
int usleep(unsigned int microseconds);
int setresuid(uid_t real, uid_t effective, uid_t saved);
int setresgid(gid_t real, gid_t effective, gid_t saved);
#endif
