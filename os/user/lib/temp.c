/* temp.c: files with a new name, the real path of a file, and system. */
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

/* Puts a name that no other process uses in place of the XXXXXX at the end;
   0 if there is none. */
static int fill(char *template) {
    static int count;
    size_t n = strlen(template);
    if (n < 6 || strcmp(template + n - 6, "XXXXXX") != 0) {
        errno = EINVAL;
        return 0;
    }
    long k = (long)getpid() * 1000 + count++;
    for (int i = 1; i <= 6; i++) {
        template[n - i] = "abcdefghijklmnopqrstuvwxyz0123456789"[k % 36];
        k /= 36;
    }
    return 1;
}

int mkostemp(char *template, int flags) {
    char *end = template + strlen(template);
    while (fill(template)) {
        int fd = open(template, O_RDWR | O_CREAT | O_EXCL | (flags & ~O_ACCMODE), 0600);
        if (fd >= 0 || errno != EEXIST)
            return fd;
        memset(end - 6, 'X', 6);
    }
    return -1;
}

int mkstemp(char *template) {
    return mkostemp(template, 0);
}

/* A file without a name, which goes when it is closed. */
FILE *tmpfile(void) {
    char name[] = "/tmp/fileXXXXXX";
    int fd = mkstemp(name);
    if (fd < 0)
        return NULL;
    unlink(name);
    FILE *f = fdopen(fd, "w+");
    if (f == NULL)
        close(fd);
    return f;
}

/* A name that no file has now. Another program may take it first, so mkstemp is
   better. */
char *tmpnam(char *name) {
    static char ours[L_tmpnam];
    struct stat st;
    int e = errno;
    if (name == NULL)
        name = ours;
    do {
        strcpy(name, "/tmp/nameXXXXXX");
        fill(name);
    } while (lstat(name, &st) == 0);
    errno = e;
    return name;
}

char *mkdtemp(char *template) {
    char *end = template + strlen(template);
    while (fill(template)) {
        if (mkdir(template, 0700) == 0)
            return template;
        if (errno != EEXIST)
            return NULL;
        memset(end - 6, 'X', 6);
    }
    return NULL;
}

char *realpath(const char *path, char *real) {
    static char made[PATH_MAX], rest[PATH_MAX], target[PATH_MAX];
    if (path == NULL || *path == 0) {
        errno = path == NULL ? EINVAL : ENOENT;
        return NULL;
    }
    if (strlen(path) >= PATH_MAX) {
        errno = ENAMETOOLONG;
        return NULL;
    }
    strcpy(rest, path);
    made[0] = 0;
    if (*path != '/' && getcwd(made, PATH_MAX) == NULL)
        return NULL;
    int links = 0;
    size_t at = 0;
    /* made is a real path without '/' at its end; rest + at is to come. */
    if (strcmp(made, "/") == 0)
        made[0] = 0;
    for (;;) {
        at += strspn(rest + at, "/");
        size_t n = strcspn(rest + at, "/");
        if (n == 0)
            break;
        const char *name = rest + at;
        at += n;
        struct stat st;
        if (n == 1 && name[0] == '.')
            continue;
        size_t end = strlen(made);
        if (n == 2 && name[0] == '.' && name[1] == '.') {
            char *slash = strrchr(made, '/');
            if (slash != NULL)
                *slash = 0;
            continue;
        }
        if (end + n + 2 > PATH_MAX) {
            errno = ENAMETOOLONG;
            return NULL;
        }
        made[end] = '/';
        memcpy(made + end + 1, name, n);
        made[end + 1 + n] = 0;
        if (lstat(made, &st) < 0)
            return NULL;
        if (!S_ISLNK(st.st_mode)) {
            if (rest[at] != 0 && !S_ISDIR(st.st_mode)) {
                errno = ENOTDIR;
                return NULL;
            }
            continue;
        }
        ssize_t m = readlink(made, target, PATH_MAX - 1);
        if (m < 0)
            return NULL;
        if (++links > SYMLOOP_MAX) {
            errno = ELOOP;
            return NULL;
        }
        if ((size_t)m + strlen(rest + at) >= PATH_MAX) {
            errno = ENAMETOOLONG;
            return NULL;
        }
        strcpy(target + m, rest + at);
        strcpy(rest, target);
        at = 0;
        made[*rest == '/' ? 0 : end] = 0;
    }
    if (made[0] == 0)
        strcpy(made, "/");
    return real == NULL ? strdup(made) : strcpy(real, made);
}

int system(const char *command) {
    if (command == NULL)
        return access("/bin/sh", X_OK) == 0;
    struct sigaction ignore, interrupt, quit;
    sigset_t child, before;
    memset(&ignore, 0, sizeof ignore);
    ignore.sa_handler = SIG_IGN;
    sigaction(SIGINT, &ignore, &interrupt);
    sigaction(SIGQUIT, &ignore, &quit);
    sigemptyset(&child);
    sigaddset(&child, SIGCHLD);
    sigprocmask(SIG_BLOCK, &child, &before);
    pid_t pid = fork();
    int status = -1;
    if (pid == 0) {
        sigaction(SIGINT, &interrupt, NULL);
        sigaction(SIGQUIT, &quit, NULL);
        sigprocmask(SIG_SETMASK, &before, NULL);
        execl("/bin/sh", "sh", "-c", command, (char *)NULL);
        _exit(127);
    }
    if (pid > 0) {
        while (waitpid(pid, &status, 0) < 0) {
            if (errno != EINTR) {
                status = -1;
                break;
            }
        }
    }
    int err = errno;
    sigaction(SIGINT, &interrupt, NULL);
    sigaction(SIGQUIT, &quit, NULL);
    sigprocmask(SIG_SETMASK, &before, NULL);
    errno = err;
    return status;
}
