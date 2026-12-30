/* at.c: descriptors: fcntl, calls relative to a directory, calls that do not
   wait, poll, select and sysconf (ADR-0090). */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <pty.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/select.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void show(const char *what, long r) {
    printf("%s: %ld%s%s\n", what, r, r < 0 ? " " : "", r < 0 ? strerror(errno) : "");
}

static void descriptors(void) {
    int fd = open("/t/f", O_RDWR | O_CREAT, 0644);
    show("F_DUPFD from 9", fcntl(fd, F_DUPFD, 9));
    show("and the next", fcntl(fd, F_DUPFD_CLOEXEC, 9));
    show("F_GETFD of them", fcntl(9, F_GETFD) * 10 + fcntl(10, F_GETFD));
    fcntl(9, F_SETFD, FD_CLOEXEC);
    fcntl(10, F_SETFD, 0);
    show("changed", fcntl(9, F_GETFD) * 10 + fcntl(10, F_GETFD));
    show("F_GETFL", fcntl(fd, F_GETFL));
    fcntl(9, F_SETFL, O_APPEND | O_WRONLY);
    show("of the same file, set through another", fcntl(fd, F_GETFL));
    write(fd, "abc", 3);
    lseek(fd, 0, SEEK_SET);
    write(fd, "def", 3);
    show("its length after two writes", lseek(fd, 0, SEEK_CUR));
    show("F_DUPFD from 81", fcntl(fd, F_DUPFD, 81));
    show("the last", fcntl(fd, F_DUPFD, 80));
    show("one more", fcntl(fd, F_DUPFD, 80));
    show("another command", fcntl(fd, 99, 0));
    show("a closed one", fcntl(20, F_GETFL));
    close(9);
    close(10);
    close(80);
    close(fd);
}

static void directories(void) {
    struct stat st;
    int d = open("/t", O_RDONLY | O_DIRECTORY);
    chdir("/");
    show("mkdirat", mkdirat(d, "sub", 0755));
    int fd = openat(d, "sub/x", O_WRONLY | O_CREAT, 0600);
    write(fd, "12345", 5);
    struct timespec times[2] = {{100, 0}, {200, 0}};
    show("futimens", futimens(fd, times));
    show("fstatat", fstatat(d, "sub/x", &st, 0));
    printf("size %ld, times %ld %ld\n", st.st_size, st.st_atime, st.st_mtime);
    close(fd);
    show("linkat", linkat(d, "sub/x", d, "y", 0));
    show("symlinkat", symlinkat("sub/x", d, "s"));
    char to[16] = "";
    show("readlinkat", readlinkat(d, "s", to, sizeof to - 1));
    printf("%s\n", to);
    show("fchmodat", fchmodat(d, "s", 0400, 0));
    show("faccessat", faccessat(d, "y", W_OK, AT_EACCESS));
    show("not of a link", fchmodat(d, "s", 0400, AT_SYMLINK_NOFOLLOW));
    show("fstatat of the link", fstatat(d, "s", &st, AT_SYMLINK_NOFOLLOW));
    printf("a link: %d\n", S_ISLNK(st.st_mode));
    int sub = open("/t/sub", O_RDONLY);
    show("renameat", renameat(d, "y", sub, "z"));
    show("from the root", access("/t/sub/z", F_OK));
    show("an absolute path", faccessat(-5, "/t/sub/z", F_OK, 0));
    show("a bad descriptor", faccessat(-5, "z", F_OK, 0));
    fd = openat(sub, "z", O_RDONLY);
    show("a file", faccessat(fd, "z", F_OK, 0));
    show("fchdir to a file", fchdir(fd));
    close(fd);
    show("fchdir", fchdir(sub));
    char here[32];
    printf("%s\n", getcwd(here, sizeof here));
    DIR *list = fdopendir(openat(d, "sub", O_RDONLY));
    int n = 0;
    while (readdir(list) != NULL)
        n++;
    rewinddir(list);
    while (readdir(list) != NULL)
        n++;
    printf("entries, twice: %d\n", n);
    show("its descriptor closes in a program", fcntl(dirfd(list), F_GETFD));
    closedir(list);
    show("unlinkat", unlinkat(sub, "x", 0));
    show("unlinkat of a full directory", unlinkat(d, "sub", AT_REMOVEDIR));
    unlinkat(sub, "z", 0);
    show("unlinkat of a directory", unlinkat(d, "sub", AT_REMOVEDIR));
    show("in one that is gone", openat(sub, "a", O_WRONLY | O_CREAT, 0600));
    show("up from there", faccessat(d, "s", F_OK, 0));
    close(sub);
    close(d);
}

/* What poll says of fd, for events. */
static int ask(int fd, int events) {
    struct pollfd p;
    p.fd = fd;
    p.events = (short)events;
    p.revents = 77;
    int r = poll(&p, 1, 0);
    return r < 0 ? -1 : p.revents;
}

static void pipes(void) {
    int fds[2];
    char buf[3000];
    memset(buf, 'x', sizeof buf);
    pipe2(fds, O_NONBLOCK | O_CLOEXEC);
    show("flags", fcntl(fds[0], F_GETFL) * 10 + fcntl(fds[0], F_GETFD));
    show("read of an empty pipe", read(fds[0], buf, 10));
    printf("poll: %d %d\n", ask(fds[0], POLLIN), ask(fds[1], POLLOUT));
    show("write of 1700", write(fds[1], buf, 1700));
    printf("poll: %d %d\n", ask(fds[0], POLLIN | POLLRDNORM), ask(fds[1], POLLOUT));
    show("write of 401, which would not be whole", write(fds[1], buf, 401));
    show("write of 400", write(fds[1], buf, 400));
    read(fds[0], buf, 600);
    show("write of 3000, as much as fits", write(fds[1], buf, 3000));
    close(fds[1]);
    show("the rest", read(fds[0], buf, 3000));
    printf("poll with no writer: %d\n", ask(fds[0], POLLIN));
    show("the end", read(fds[0], buf, 10));
    close(fds[0]);
    pipe(fds);
    close(fds[0]);
    printf("poll with no reader: %d\n", ask(fds[1], POLLOUT));
    close(fds[1]);
    printf("poll of a closed one: %d, of none: %d, of a file: %d\n", ask(fds[1], POLLIN),
           ask(-1, POLLIN), ask(1, 0));
}

/* Two writers of whole lines never mix them, though the pipe fills up. */
static void whole_writes(void) {
    int fds[2];
    pipe(fds);
    for (int k = 0; k < 3; k++) {
        if (fork() == 0) {
            char line[400];
            memset(line, 'a' + k, sizeof line);
            for (int i = 0; i < 30; i++)
                write(fds[1], line, sizeof line);
            _exit(0);
        }
    }
    close(fds[1]);
    char line[400];
    int lines = 0, mixed = 0, at = 0;
    ssize_t n;
    while ((n = read(fds[0], line + at, sizeof line - at)) > 0) {
        at += n;
        if (at < (int)sizeof line)
            continue;
        for (int i = 1; i < at; i++) {
            if (line[i] != line[0]) {
                mixed++;
                break;
            }
        }
        lines++;
        at = 0;
    }
    while (wait(NULL) > 0) {
    }
    printf("%d lines, %d mixed\n", lines, mixed);
    close(fds[0]);
}

static void terminals(void) {
    int m, s;
    char buf[600];
    openpty(&m, &s, NULL, NULL, NULL);
    fcntl(m, F_SETFL, O_NONBLOCK);
    fcntl(s, F_SETFL, O_NONBLOCK);
    show("read of the master", read(m, buf, 10));
    show("read of the slave", read(s, buf, 10));
    memset(buf, 'x', sizeof buf);
    show("write of 600 to the master", write(m, buf, 600));
    show("and one more", write(m, "x", 1));
    printf("poll: %d\n", ask(m, POLLIN | POLLOUT));
    show("but Ctrl-C goes in", write(m, "\x03", 1));
    printf("poll: %d %d\n", ask(m, POLLIN | POLLOUT), ask(s, POLLIN | POLLOUT));
    int n = 0;
    while (write(s, buf, 100) > 0)
        n++;
    printf("the slave writes %d times, poll: %d\n", n, ask(s, POLLOUT));
    close(m);
    close(s);
}

static void on_signal(int s) {
    (void)s;
}

static void selects(void) {
    int a[2], b[2];
    pipe(a);
    pipe(b);
    fd_set in, out;
    FD_ZERO(&in);
    FD_ZERO(&out);
    FD_SET(a[0], &in);
    FD_SET(b[0], &in);
    FD_SET(b[1], &out);
    struct timeval none = {0, 0};
    write(b[1], "x", 1);
    show("select", select(b[1] + 1, &in, &out, NULL, &none));
    printf("%d %d %d\n", FD_ISSET(a[0], &in), FD_ISSET(b[0], &in), FD_ISSET(b[1], &out));
    FD_ZERO(&in);
    FD_SET(a[0], &in);
    struct timeval soon = {0, 50000};
    show("nothing comes", select(a[0] + 1, &in, NULL, NULL, &soon));
    printf("%d\n", FD_ISSET(a[0], &in));
    pid_t pid = fork();
    if (pid == 0) {
        struct timespec t = {0, 60000000};
        nanosleep(&t, NULL);
        write(a[1], "x", 1);
        _exit(0);
    }
    FD_SET(a[0], &in);
    show("a child writes", select(a[0] + 1, &in, NULL, NULL, NULL));
    waitpid(pid, NULL, 0);
    FD_SET(25, &in);
    show("a closed one", select(26, &in, NULL, NULL, &none));

    /* A signal that is blocked but for the wait ends it. */
    sigset_t block, open_set, now;
    sigemptyset(&block);
    sigaddset(&block, SIGUSR1);
    sigemptyset(&open_set);
    sigprocmask(SIG_BLOCK, &block, NULL);
    struct sigaction act;
    memset(&act, 0, sizeof act);
    act.sa_handler = on_signal;
    act.sa_flags = SA_RESTART;
    sigaction(SIGUSR1, &act, NULL);
    raise(SIGUSR1);
    struct timespec second = {1, 0};
    show("pselect with a signal", pselect(0, NULL, NULL, NULL, &second, &open_set));
    sigprocmask(SIG_BLOCK, NULL, &now);
    printf("blocked again: %d\n", sigismember(&now, SIGUSR1));
    struct timespec nothing = {0, 0};
    show("and without one", pselect(0, NULL, NULL, NULL, &nothing, &open_set));
    sigprocmask(SIG_BLOCK, NULL, &now);
    printf("blocked again: %d\n", sigismember(&now, SIGUSR1));
    close(a[0]);
    close(a[1]);
    close(b[0]);
    close(b[1]);
}

static void limits(void) {
    printf("sysconf: %ld %ld %ld\n", sysconf(_SC_OPEN_MAX), sysconf(_SC_PAGESIZE),
           sysconf(_SC_THREADS));
    int n = 0;
    while (dup(1) >= 0)
        n++;
    printf("descriptors: %d\n", n + 3);
    while (n > 0)
        close(2 + n--);
    errno = 0;
    show("pathconf", pathconf("/t", _PC_PIPE_BUF));
    show("of nothing", pathconf("/none", _PC_NAME_MAX));
    show("another name", sysconf(1000));
    FILE *f = fopen("/t/f", "rb");
    char line[8] = "";
    printf("rb: %s\n", fgets(line, sizeof line, f));
    fclose(f);
    printf("x: %d\n", fopen("/t/f", "wx") == NULL && errno == EEXIST);
    printf("fdopen: %d\n", fdopen(0, "q") == NULL && errno == EINVAL);
}

int main(void) {
    mkdir("/t", 0755);
    descriptors();
    directories();
    pipes();
    whole_writes();
    terminals();
    selects();
    limits();
    return 0;
}
