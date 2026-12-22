/* Pseudo-terminals, /dev/tty, O_NOCTTY and O_CLOEXEC (ADR-0089), checked
   from C. */
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pty.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/wait.h>
#include <termios.h>
#include <unistd.h>

static volatile int count;

static void on_signal(int sig) {
    (void)sig;
    count++;
}

static const char *why(long failed) {
    return failed < 0 ? strerror(errno) : "ok";
}

/* Shows what is read from fd, with its control characters, until text has come,
   or the end. */
static void expect(const char *what, int fd, const char *text) {
    char got[400];
    int n = 0;
    got[0] = 0;
    while (strstr(got, text) == NULL && n < 399) {
        struct pollfd w;
        w.fd = fd;
        w.events = POLLIN;
        /* 5 s are enough for anything here. */
        if (poll(&w, 1, 5000) == 0) {
            printf("(nothing) ");
            break;
        }
        ssize_t r = read(fd, got + n, (size_t)(399 - n));
        if (r <= 0)
            break;
        n += (int)r;
        got[n] = 0;
    }
    printf("%s: ", what);
    for (int i = 0; i < n; i++) {
        if (got[i] < ' ')
            printf("^%c", got[i] + 64);
        else
            printf("%c", got[i]);
    }
    printf("\n");
}

static void type(int fd, const char *text) {
    write(fd, text, strlen(text));
}

static int events(int fd, int asked) {
    struct pollfd p;
    p.fd = fd;
    p.events = (short)asked;
    p.revents = 0;
    poll(&p, 1, 0);
    return p.revents;
}

static void ends(const char *what, pid_t pid) {
    int s = 0;
    waitpid(pid, &s, 0);
    if (WIFSIGNALED(s))
        printf("%s: signal %d\n", what, WTERMSIG(s));
    else
        printf("%s: exit %d\n", what, WEXITSTATUS(s));
}

/* A child on a terminal of its own: reads lines and answers. */
static void child(void) {
    char line[80];
    struct winsize size;
    int tty = open("/dev/tty", O_RDWR);
    ioctl(tty, TIOCGWINSZ, &size);
    printf("%s, leader %d, front %d, %d by %d\n", ttyname(0), getsid(0) == getpid(),
           tcgetpgrp(tty) == getpgrp(), size.ws_row, size.ws_col);
    close(tty);
    fflush(stdout);
    signal(SIGWINCH, on_signal);
    signal(SIGINT, on_signal);
    siginterrupt(SIGINT, 1);
    for (;;) {
        ssize_t n = read(0, line, sizeof line - 1);
        if (n < 0) {
            printf("%s\n", strerror(errno));
        } else if (n == 0) {
            printf("end after %d\n", count);
            fflush(stdout);
            _exit(3);
        } else {
            line[n - 1] = 0;
            printf("<%s>\n", line);
        }
        fflush(stdout);
    }
}

int main(int argc, char **argv) {
    char name[32];
    struct winsize size;
    int master, slave;
    if (argc > 1) {
        /* What execve left open. */
        printf("%d: %s, %d: %s\n", atoi(argv[1]), why(write(atoi(argv[1]), "", 0)), atoi(argv[2]),
               why(write(atoi(argv[2]), "", 0)));
        return 0;
    }
    memset(&size, 0, sizeof size);
    size.ws_row = 10;
    size.ws_col = 40;
    pid_t pid = forkpty(&master, name, NULL, &size);
    if (pid == 0)
        child();
    printf("%s, %s\n", name, ptsname(master));
    expect("starts", master, "\n");
    /* What is typed shows once the child waits for it. */
    type(master, "one");
    expect("echo", master, "one");
    type(master, "\n");
    expect("a line", master, ">\r\n");
    type(master, "tx");
    expect("echo", master, "tx");
    type(master, "\177wo\r");
    expect("erased", master, ">\r\n");
    type(master, "gone");
    expect("echo", master, "gone");
    type(master, "\003");
    expect("Ctrl-C", master, "call\r\n");
    size.ws_row = 20;
    ioctl(master, TIOCSWINSZ, &size);
    printf("front: %d\n", tcgetpgrp(master) == pid);
    printf("quiet: %d\n", events(master, POLLIN | POLLOUT));
    type(master, "\004");
    expect("Ctrl-D", master, "3\r\n");
    ends("child", pid);
    printf("over: %d\n", events(master, POLLIN));
    printf("read: %s\n", why(read(master, name, 1)));
    close(master);

    /* Raw, and more output than there is room for. */
    openpty(&master, &slave, NULL, NULL, NULL);
    struct termios t;
    tcgetattr(slave, &t);
    cfmakeraw(&t);
    tcsetattr(slave, TCSANOW, &t);
    pid = fork();
    if (pid == 0) {
        char line[100];
        memset(line, 'x', 99);
        line[99] = '\n';
        close(master);
        for (int i = 0; i < 50; i++)
            write(slave, line, 100);
        _exit(0);
    }
    long total = 0, lines = 0;
    while (total < 5000) {
        char buf[300];
        ssize_t n = read(master, buf, sizeof buf);
        for (int i = 0; i < n; i++)
            lines += buf[i] == '\n';
        total += n;
    }
    printf("raw: %ld in %ld lines\n", total, lines);
    ends("writer", pid);
    type(master, "\003\r");
    read(slave, name, 1);
    printf("as typed: %d", name[0]);
    read(slave, name, 1);
    printf(" %d\n", name[0]);
    close(master);
    printf("no master: read %ld, write %s\n", (long)read(slave, name, 1), why(write(slave, "x", 1)));
    close(slave);
    printf("slave alone: %s\n", why(open("/dev/pts/0", O_RDWR)));

    /* The session hears that its terminal is gone. */
    pid = forkpty(&master, NULL, NULL, NULL);
    if (pid == 0) {
        printf("up\n");
        fflush(stdout);
        for (;;)
            pause();
    }
    expect("starts", master, "\n");
    close(master);
    ends("hung up", pid);

    /* Who may open what. */
    int all[9];
    int n = 0;
    while (n < 9 && (all[n] = posix_openpt(O_RDWR | O_CLOEXEC)) >= 0)
        n++;
    printf("%d at once, then %s\n", n, strerror(errno));
    for (int i = 1; i < n; i++)
        close(all[i]);
    pid = fork();
    if (pid == 0) {
        setuid(1000);
        printf("another user: %s\n", why(open("/dev/pts/0", O_RDWR)));
        setsid();
        printf("no terminal: %s\n", why(open("/dev/tty", O_RDWR)));
        fflush(stdout);
        int mine = posix_openpt(O_RDWR);
        int fd = open(ptsname(mine), O_RDWR | O_NOCTTY);
        printf("O_NOCTTY: %d", open("/dev/tty", O_RDWR));
        close(fd);
        fd = open(ptsname(mine), O_RDWR);
        printf(", then %d\n", open("/dev/tty", O_RDWR) >= 0);
        fflush(stdout);
        _exit(0);
    }
    ends("other", pid);
    char a[8], b[8];
    int kept = dup(all[0]);
    snprintf(a, sizeof a, "%d", all[0]);
    snprintf(b, sizeof b, "%d", kept);
    char *args[4];
    args[0] = argv[0];
    args[1] = a;
    args[2] = b;
    args[3] = NULL;
    fflush(stdout);
    execv("/bin/sh", args);
    return 1;
}
