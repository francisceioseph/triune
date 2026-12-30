/* pty.c: pseudo-terminals (ADR-0089), and the name of a terminal. */
#include <errno.h>
#include <fcntl.h>
#include <pty.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define PTYS 8

int posix_openpt(int flags) {
    return open("/dev/ptmx", flags);
}

/* The slave is of the user who opened the master from the start, and it has no
   lock. */
int grantpt(int master) {
    int n;
    return ioctl(master, TIOCGPTN, &n);
}

int unlockpt(int master) {
    return grantpt(master);
}

char *ptsname(int master) {
    static char name[32];
    int n;
    if (ioctl(master, TIOCGPTN, &n) < 0)
        return NULL;
    snprintf(name, sizeof name, "/dev/pts/%d", n);
    return name;
}

/* The name whose file fd is, as this is what tells devices apart. */
char *ttyname(int fd) {
    static char name[32];
    struct stat st, there;
    if (!isatty(fd) || fstat(fd, &st) < 0)
        return NULL;
    for (int i = -1; i < PTYS; i++) {
        if (i < 0)
            strcpy(name, "/dev/console");
        else
            snprintf(name, sizeof name, "/dev/pts/%d", i);
        if (stat(name, &there) == 0 && there.st_ino == st.st_ino)
            return name;
    }
    errno = ENOTTY;
    return NULL;
}

int openpty(int *master, int *slave, char *name, const struct termios *t, const struct winsize *size) {
    int m = posix_openpt(O_RDWR | O_NOCTTY | O_CLOEXEC);
    if (m < 0)
        return -1;
    char *path = ptsname(m);
    int s = path == NULL ? -1 : open(path, O_RDWR | O_NOCTTY);
    if (s < 0) {
        int err = errno;
        close(m);
        errno = err;
        return -1;
    }
    if (name != NULL)
        strcpy(name, path);
    if (t != NULL)
        tcsetattr(s, TCSANOW, t);
    if (size != NULL)
        ioctl(s, TIOCSWINSZ, (void *)size);
    *master = m;
    *slave = s;
    return 0;
}

/* The caller leads a new session whose terminal is slave, its standard
   files. */
int login_tty(int slave) {
    if (setsid() < 0 || ioctl(slave, TIOCSCTTY, NULL) < 0)
        return -1;
    for (int fd = 0; fd < 3; fd++) {
        if (fd != slave && dup2(slave, fd) < 0)
            return -1;
    }
    if (slave > 2)
        close(slave);
    return 0;
}

pid_t forkpty(int *master, char *name, const struct termios *t, const struct winsize *size) {
    int slave;
    if (openpty(master, &slave, name, t, size) < 0)
        return -1;
    pid_t pid = fork();
    if (pid == 0) {
        close(*master);
        if (login_tty(slave) < 0)
            _exit(127);
        return 0;
    }
    int err = errno;
    close(slave);
    if (pid < 0) {
        close(*master);
        errno = err;
    }
    return pid;
}

/* The names as ptsname and ttyname give them, in a buffer of the caller's. */
static int copy_name(const char *from, char *to, size_t size) {
    return from == NULL ? errno : strlcpy(to, from, size) >= size ? ERANGE : 0;
}

int ptsname_r(int master, char *name, size_t size) {
    int before = errno;
    int e = copy_name(ptsname(master), name, size);
    errno = before;
    return e;
}

int ttyname_r(int fd, char *name, size_t size) {
    int before = errno;
    int e = copy_name(ttyname(fd), name, size);
    errno = before;
    return e;
}

char *ctermid(char *name) {
    static char ours[L_ctermid];
    return strcpy(name == NULL ? ours : name, "/dev/tty");
}
