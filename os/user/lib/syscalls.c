/* syscalls.c: the system calls of Triune OS as C functions
   (os/interface.md). Each converts its arguments to words, traps through
   __syscall, and turns a result of −errno into −1 with errno set. */
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdarg.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/sysinfo.h>
#include <time.h>
#include <sys/utsname.h>
#include <sys/wait.h>
#include <unistd.h>

typedef __tword word;
word __syscall(word n, word a, word b, word c, word d, word e);

static long ret(word r) {
    if (r < 0) {
        errno = (int)-r;
        return -1;
    }
    return (long)r;
}

int ioctl(int fd, unsigned long request, void *arg) {
    return (int)ret(__syscall(29, fd, (word)request, (word)arg, 0, 0));
}

ssize_t read(int fd, void *buf, size_t n) {
    return ret(__syscall(63, fd, (word)buf, (word)n, 0, 0));
}

ssize_t write(int fd, const void *buf, size_t n) {
    return ret(__syscall(64, fd, (word)buf, (word)n, 0, 0));
}

int open(const char *path, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) {
        va_list ap;
        va_start(ap, flags);
        mode = va_arg(ap, mode_t);
        va_end(ap);
    }
    return openat(AT_FDCWD, path, flags, mode);
}

int openat(int dirfd, const char *path, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) {
        va_list ap;
        va_start(ap, flags);
        mode = va_arg(ap, mode_t);
        va_end(ap);
    }
    return (int)ret(__syscall(56, dirfd, (word)path, flags, mode, 0));
}

int fcntl(int fd, int command, ...) {
    int value = 0;
    if (command != F_GETFD && command != F_GETFL) {
        va_list ap;
        va_start(ap, command);
        value = va_arg(ap, int);
        va_end(ap);
    }
    return (int)ret(__syscall(25, fd, command, value, 0, 0));
}

int creat(const char *path, mode_t mode) {
    return open(path, O_WRONLY | O_CREAT | O_TRUNC, mode);
}

int close(int fd) {
    return (int)ret(__syscall(57, fd, 0, 0, 0, 0));
}

off_t lseek(int fd, off_t off, int whence) {
    return ret(__syscall(62, fd, (word)off, whence, 0, 0));
}

int dup(int fd) {
    return (int)ret(__syscall(23, fd, 0, 0, 0, 0));
}

int dup2(int fd, int to) {
    if (fd == to)
        return to;
    return (int)ret(__syscall(24, fd, (word)to, 0, 0, 0));
}

int dup3(int fd, int to, int flags) {
    return (int)ret(__syscall(24, fd, (word)to, flags, 0, 0));
}

int pipe2(int fds[2], int flags) {
    return (int)ret(__syscall(59, (word)fds, flags, 0, 0, 0));
}

int pipe(int fds[2]) {
    return pipe2(fds, 0);
}

int execve(const char *path, char *const argv[], char *const envp[]) {
    return (int)ret(__syscall(221, (word)path, (word)argv, (word)envp, 0, 0));
}

int execv(const char *path, char *const argv[]) {
    return execve(path, argv, environ);
}

/* Whether the file at path is a program that cannot run here, as one that was
   linked with other libraries (ADR-0083): it starts with octets that no text
   has. */
static int is_binary(const char *path) {
    char start[4];
    int fd = open(path, O_RDONLY);
    if (fd < 0)
        return 0;
    ssize_t n = read(fd, start, sizeof start);
    close(fd);
    for (ssize_t i = 0; i < n; i++) {
        if (start[i] == 0)
            return 1;
    }
    return 0;
}

/* Runs the file at path. One that is no program is a script, which the
   shell runs with the same arguments (ADR-0071), put in args, which has room
   for two more than argv. */
static int run_file(const char *path, char *const argv[], char *const envp[], char **args) {
    execve(path, argv, envp);
    if (errno != ENOEXEC || args == NULL)
        return -1;
    if (is_binary(path)) {
        errno = ENOEXEC;
        return -1;
    }
    args[0] = "sh";
    args[1] = (char *)path;
    int k = 2;
    for (int i = 1; argv[0] != NULL && argv[i] != NULL; i++)
        args[k++] = argv[i];
    args[k] = NULL;
    return execve("/bin/sh", args, envp);
}

/* Runs file from each directory of PATH in turn, /bin if PATH is not set,
   unless its name holds a slash. Needs no memory of its own, so that a child
   that borrows its parent's memory may call it (spawn.c). */
int __exec_search(const char *file, char *const argv[], char *const envp[], char **args) {
    if (strchr(file, '/') != NULL)
        return run_file(file, argv, envp, args);
    const char *dirs = getenv("PATH");
    if (dirs == NULL)
        dirs = "/bin";
    size_t n = strlen(file);
    int err = ENOENT;
    for (;;) {
        const char *end = strchr(dirs, ':');
        size_t len = end != NULL ? (size_t)(end - dirs) : strlen(dirs);
        char path[128];
        if (len + n + 2 > sizeof path) {
            err = ENAMETOOLONG;
        } else {
            memcpy(path, dirs, len);
            if (len == 0)
                path[len++] = '.';
            path[len] = '/';
            strcpy(path + len + 1, file);
            run_file(path, argv, envp, args);
            if (errno != ENOENT && errno != ENOTDIR)
                err = errno;
        }
        if (end == NULL)
            break;
        dirs = end + 1;
    }
    errno = err;
    return -1;
}

/* Room for the arguments of a script, for run_file. */
char **__script_args(char *const argv[]) {
    int n = 0;
    while (argv[n] != NULL)
        n++;
    return malloc((size_t)(n + 3) * sizeof(char *));
}

int execvp(const char *file, char *const argv[]) {
    char **args = __script_args(argv);
    __exec_search(file, argv, environ, args);
    int err = errno;
    free(args);
    errno = err;
    return -1;
}

_Noreturn void _exit(int status) {
    __syscall(94, status, 0, 0, 0, 0);
    for (;;) {
    }
}

pid_t wait(int *status) {
    return waitpid(-1, status, 0);
}

pid_t waitpid(pid_t pid, int *status, int options) {
    return (pid_t)ret(__syscall(260, pid, (word)status, options, 0, 0));
}

pid_t getpid(void) {
    return (pid_t)ret(__syscall(172, 0, 0, 0, 0, 0));
}

pid_t getppid(void) {
    return (pid_t)ret(__syscall(173, 0, 0, 0, 0, 0));
}

int kill(pid_t pid, int sig) {
    return (int)ret(__syscall(129, pid, sig, 0, 0, 0));
}

int sched_yield(void) {
    return (int)ret(__syscall(124, 0, 0, 0, 0, 0));
}

int chdir(const char *path) {
    return (int)ret(__syscall(49, (word)path, 0, 0, 0, 0));
}

int fchdir(int fd) {
    return (int)ret(__syscall(50, fd, 0, 0, 0, 0));
}

char *getcwd(char *buf, size_t size) {
    if (ret(__syscall(17, (word)buf, (word)size, 0, 0, 0)) < 0)
        return NULL;
    return buf;
}

int mkdirat(int dirfd, const char *path, mode_t mode) {
    return (int)ret(__syscall(34, dirfd, (word)path, mode, 0, 0));
}

int mkdir(const char *path, mode_t mode) {
    return mkdirat(AT_FDCWD, path, mode);
}

int unlinkat(int dirfd, const char *path, int flags) {
    return (int)ret(__syscall(35, dirfd, (word)path, flags, 0, 0));
}

int unlink(const char *path) {
    return unlinkat(AT_FDCWD, path, 0);
}

int rmdir(const char *path) {
    return unlinkat(AT_FDCWD, path, AT_REMOVEDIR);
}

int renameat(int olddir, const char *old, int newdir, const char *new) {
    return (int)ret(__syscall(38, olddir, (word)old, newdir, (word)new, 0));
}

int rename(const char *old, const char *new) {
    return renameat(AT_FDCWD, old, AT_FDCWD, new);
}

int linkat(int olddir, const char *old, int newdir, const char *new, int flags) {
    return (int)ret(__syscall(37, olddir, (word)old, newdir, (word)new, flags));
}

int link(const char *old, const char *new) {
    return linkat(AT_FDCWD, old, AT_FDCWD, new, 0);
}

int faccessat(int dirfd, const char *path, int mode, int flags) {
    return (int)ret(__syscall(439, dirfd, (word)path, mode, flags, 0));
}

int access(const char *path, int mode) {
    return faccessat(AT_FDCWD, path, mode, 0);
}

int ftruncate(int fd, off_t length) {
    return (int)ret(__syscall(46, fd, (word)length, 0, 0, 0));
}

int fsync(int fd) {
    return (int)ret(__syscall(82, fd, 0, 0, 0, 0));
}

int fdatasync(int fd) {
    return (int)ret(__syscall(83, fd, 0, 0, 0, 0));
}

void sync(void) {
    __syscall(81, 0, 0, 0, 0, 0);
}

int truncate(const char *path, off_t length) {
    int fd = open(path, O_WRONLY);
    if (fd < 0)
        return -1;
    int r = ftruncate(fd, length);
    int err = errno;
    close(fd);
    errno = err;
    return r;
}

int fstat(int fd, struct stat *st) {
    return (int)ret(__syscall(80, fd, (word)st, 0, 0, 0));
}

int fstatat(int dirfd, const char *path, struct stat *st, int flags) {
    return (int)ret(__syscall(79, dirfd, (word)path, (word)st, flags, 0));
}

int stat(const char *path, struct stat *st) {
    return fstatat(AT_FDCWD, path, st, 0);
}

int lstat(const char *path, struct stat *st) {
    return fstatat(AT_FDCWD, path, st, AT_SYMLINK_NOFOLLOW);
}

int symlinkat(const char *target, int dirfd, const char *path) {
    return (int)ret(__syscall(36, (word)target, dirfd, (word)path, 0, 0));
}

int symlink(const char *target, const char *path) {
    return symlinkat(target, AT_FDCWD, path);
}

ssize_t readlinkat(int dirfd, const char *path, char *buf, size_t n) {
    return (ssize_t)ret(__syscall(78, dirfd, (word)path, (word)buf, (word)n, 0));
}

ssize_t readlink(const char *path, char *buf, size_t n) {
    return readlinkat(AT_FDCWD, path, buf, n);
}

/* A symbolic link has no mode of its own to change. */
int fchmodat(int dirfd, const char *path, mode_t mode, int flags) {
    if (flags != 0) {
        errno = flags == AT_SYMLINK_NOFOLLOW ? ENOTSUP : EINVAL;
        return -1;
    }
    return (int)ret(__syscall(53, dirfd, (word)path, mode, 0, 0));
}

int chmod(const char *path, mode_t mode) {
    return fchmodat(AT_FDCWD, path, mode, 0);
}

int fchmod(int fd, mode_t mode) {
    return (int)ret(__syscall(52, fd, mode, 0, 0, 0));
}

int fchownat(int dirfd, const char *path, uid_t uid, gid_t gid, int flags) {
    return (int)ret(__syscall(54, dirfd, (word)path, uid, gid, flags));
}

int chown(const char *path, uid_t uid, gid_t gid) {
    return fchownat(AT_FDCWD, path, uid, gid, 0);
}

int lchown(const char *path, uid_t uid, gid_t gid) {
    return fchownat(AT_FDCWD, path, uid, gid, AT_SYMLINK_NOFOLLOW);
}

int fchown(int fd, uid_t uid, gid_t gid) {
    return (int)ret(__syscall(55, fd, uid, gid, 0, 0));
}

mode_t umask(mode_t mask) {
    return (mode_t)__syscall(166, mask, 0, 0, 0, 0);
}

uid_t getuid(void) {
    return (uid_t)__syscall(174, 0, 0, 0, 0, 0);
}

uid_t geteuid(void) {
    return (uid_t)__syscall(175, 0, 0, 0, 0, 0);
}

gid_t getgid(void) {
    return (gid_t)__syscall(176, 0, 0, 0, 0, 0);
}

gid_t getegid(void) {
    return (gid_t)__syscall(177, 0, 0, 0, 0, 0);
}

int setuid(uid_t uid) {
    return (int)ret(__syscall(146, uid, 0, 0, 0, 0));
}

int setgid(gid_t gid) {
    return (int)ret(__syscall(144, gid, 0, 0, 0, 0));
}

int setreuid(uid_t real, uid_t effective) {
    return (int)ret(__syscall(145, real, effective, 0, 0, 0));
}

int setregid(gid_t real, gid_t effective) {
    return (int)ret(__syscall(143, real, effective, 0, 0, 0));
}

/* Takes the console, the screen and the pointer from all but root who opened them. */
int vhangup(void) {
    return (int)ret(__syscall(58, 0, 0, 0, 0, 0));
}

int getgroups(int size, gid_t *list) {
    return (int)ret(__syscall(158, size, (word)list, 0, 0, 0));
}

int setgroups(size_t size, const gid_t *list) {
    return (int)ret(__syscall(159, (word)size, (word)list, 0, 0, 0));
}

/* Unlike setuid, it never changes the real or the saved user. */
int seteuid(uid_t uid) {
    return setreuid((uid_t)-1, uid);
}

int setegid(gid_t gid) {
    return setregid((gid_t)-1, gid);
}

int uname(struct utsname *u) {
    return (int)ret(__syscall(160, (word)u, 0, 0, 0, 0));
}

int sysinfo(struct sysinfo *s) {
    return (int)ret(__syscall(179, (word)s, 0, 0, 0, 0));
}

int getrusage(int who, struct rusage *r) {
    return (int)ret(__syscall(165, who, (word)r, 0, 0, 0));
}

/* The kernel gives 20 less the value, so that no value looks like an error. */
int getpriority(int which, id_t who) {
    long r = ret(__syscall(141, which, who, 0, 0, 0));
    return r < 0 ? -1 : (int)(20 - r);
}

int setpriority(int which, id_t who, int value) {
    return (int)ret(__syscall(140, which, who, value, 0, 0));
}

int nice(int more) {
    if (setpriority(PRIO_PROCESS, 0, getpriority(PRIO_PROCESS, 0) + more) < 0) {
        if (errno == EACCES)
            errno = EPERM;
        return -1;
    }
    return getpriority(PRIO_PROCESS, 0);
}

long __getdents(int fd, void *buf, size_t n) {
    return ret(__syscall(61, fd, (word)buf, (word)n, 0, 0));
}

int getpagesize(void) {
    return 2187;
}

static word current_brk;

int brk(void *addr) {
    word r = __syscall(214, (word)addr, 0, 0, 0, 0);
    current_brk = r;
    if (r != (word)addr) {
        errno = ENOMEM;
        return -1;
    }
    return 0;
}

void *sbrk(long inc) {
    if (current_brk == 0)
        current_brk = __syscall(214, 0, 0, 0, 0, 0);
    word old = current_brk;
    if (inc == 0)
        return (void *)old;
    if (brk((void *)(old + (word)inc)) < 0)
        return (void *)-1;
    return (void *)old;
}

/* remove: unlink for a file, rmdir for a directory. */
int remove(const char *path) {
    if (unlink(path) == 0)
        return 0;
    if (errno != EISDIR)
        return -1;
    return rmdir(path);
}

int futimens(int fd, const struct timespec *times) {
    return (int)ret(__syscall(88, fd, 0, (word)times, 0, 0));
}

int utimensat(int dirfd, const char *path, const struct timespec *times, int flags) {
    if (path == NULL) {
        errno = EFAULT;           /* not futimens by mistake */
        return -1;
    }
    return (int)ret(__syscall(88, dirfd, (word)path, (word)times, flags, 0));
}
