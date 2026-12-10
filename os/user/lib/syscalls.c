/* syscalls.c: the system calls of Triune OS as C functions
   (os/interface.md). Each converts its arguments to words, traps through
   __syscall, and turns a result of −errno into −1 with errno set. */
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/utsname.h>
#include <sys/wait.h>
#include <unistd.h>

typedef __tword word;
word __syscall(word n, word a, word b, word c, word d, word e);

int errno;

static long ret(word r) {
    if (r < 0) {
        errno = (int)-r;
        return -1;
    }
    return (long)r;
}

ssize_t read(int fd, void *buf, size_t n) {
    return ret(__syscall(63, (word)fd, (word)buf, (word)n, 0, 0));
}

ssize_t write(int fd, const void *buf, size_t n) {
    return ret(__syscall(64, (word)fd, (word)buf, (word)n, 0, 0));
}

int open(const char *path, int flags, ...) {
    return (int)ret(__syscall(56, -100, (word)path, (word)flags, 0, 0));
}

int creat(const char *path, mode_t mode) {
    (void)mode;
    return open(path, O_WRONLY | O_CREAT | O_TRUNC);
}

int close(int fd) {
    return (int)ret(__syscall(57, (word)fd, 0, 0, 0, 0));
}

off_t lseek(int fd, off_t off, int whence) {
    return ret(__syscall(62, (word)fd, (word)off, (word)whence, 0, 0));
}

int dup(int fd) {
    return (int)ret(__syscall(23, (word)fd, 0, 0, 0, 0));
}

int dup2(int fd, int to) {
    if (fd == to)
        return to;
    return (int)ret(__syscall(24, (word)fd, (word)to, 0, 0, 0));
}

int pipe(int fds[2]) {
    return (int)ret(__syscall(59, (word)fds, 0, 0, 0, 0));
}

pid_t fork(void) {
    return (pid_t)ret(__syscall(220, 17, 0, 0, 0, 0));
}

int execve(const char *path, char *const argv[], char *const envp[]) {
    return (int)ret(__syscall(221, (word)path, (word)argv, (word)envp, 0, 0));
}

int execv(const char *path, char *const argv[]) {
    return execve(path, argv, NULL);
}

/* Runs file from /bin unless its name holds a slash. */
int execvp(const char *file, char *const argv[]) {
    if (strchr(file, '/') != NULL)
        return execv(file, argv);
    char path[128];
    size_t n = strlen(file);
    if (n + 6 > sizeof path) {
        errno = ENAMETOOLONG;
        return -1;
    }
    strcpy(path, "/bin/");
    strcat(path, file);
    return execv(path, argv);
}

_Noreturn void _exit(int status) {
    __syscall(93, (word)status, 0, 0, 0, 0);
    for (;;) {
    }
}

pid_t wait(int *status) {
    return waitpid(-1, status, 0);
}

pid_t waitpid(pid_t pid, int *status, int options) {
    return (pid_t)ret(__syscall(260, (word)pid, (word)status, (word)options, 0, 0));
}

pid_t getpid(void) {
    return (pid_t)ret(__syscall(172, 0, 0, 0, 0, 0));
}

pid_t getppid(void) {
    return (pid_t)ret(__syscall(173, 0, 0, 0, 0, 0));
}

int kill(pid_t pid, int sig) {
    return (int)ret(__syscall(129, (word)pid, (word)sig, 0, 0, 0));
}

int sched_yield(void) {
    return (int)ret(__syscall(124, 0, 0, 0, 0, 0));
}

int chdir(const char *path) {
    return (int)ret(__syscall(49, (word)path, 0, 0, 0, 0));
}

char *getcwd(char *buf, size_t size) {
    if (ret(__syscall(17, (word)buf, (word)size, 0, 0, 0)) < 0)
        return NULL;
    return buf;
}

int mkdir(const char *path, mode_t mode) {
    return (int)ret(__syscall(34, -100, (word)path, (word)mode, 0, 0));
}

int unlink(const char *path) {
    return (int)ret(__syscall(35, -100, (word)path, 0, 0, 0));
}

int rmdir(const char *path) {
    return (int)ret(__syscall(35, -100, (word)path, AT_REMOVEDIR, 0, 0));
}

int fstat(int fd, struct stat *st) {
    return (int)ret(__syscall(80, (word)fd, (word)st, 0, 0, 0));
}

int stat(const char *path, struct stat *st) {
    int fd = open(path, O_RDONLY);
    if (fd < 0)
        return -1;
    int r = fstat(fd, st);
    close(fd);
    return r;
}

int isatty(int fd) {
    struct stat st;
    if (fstat(fd, &st) < 0)
        return 0;
    return S_ISCHR(st.st_mode);
}

int uname(struct utsname *u) {
    return (int)ret(__syscall(160, (word)u, 0, 0, 0, 0));
}

long __getdents(int fd, void *buf, size_t n) {
    return ret(__syscall(61, (word)fd, (word)buf, (word)n, 0, 0));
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
