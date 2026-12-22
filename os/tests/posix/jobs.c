/* Sessions, stopping and continuing, calls that start again and siginfo_t
   (ADR-0088), checked from C. */
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/wait.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>

static volatile int count;
static volatile int code, value;
static volatile pid_t from;

static void on_signal(int sig) {
    (void)sig;
    count++;
}

static void on_info(int sig, siginfo_t *info, void *context) {
    (void)context;
    count++;
    code = info->si_code;
    from = info->si_pid;
    value = info->si_status;
    if (info->si_signo != sig)
        value = -1;
}

static void on_fault(int sig, siginfo_t *info, void *context) {
    (void)context;
    _exit(sig == SIGSEGV && info->si_addr == (void *)12345 ? 5 : 2);
}

static const char *why(long failed) {
    return failed < 0 ? strerror(errno) : "ok";
}

static void nap(long ms) {
    struct timespec t;
    t.tv_sec = ms / 1000;
    t.tv_nsec = ms % 1000 * 1000000;
    nanosleep(&t, NULL);
}

static long now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static void tell(const char *what, pid_t pid, int options) {
    int s = 0;
    pid_t got = waitpid(pid, &s, options);
    if (got <= 0)
        printf("%s: %d\n", what, (int)got);
    else if (WIFSTOPPED(s))
        printf("%s: stopped by %d\n", what, WSTOPSIG(s));
    else if (WIFCONTINUED(s))
        printf("%s: continued\n", what);
    else if (WIFSIGNALED(s))
        printf("%s: signal %d\n", what, WTERMSIG(s));
    else
        printf("%s: exit %d\n", what, WEXITSTATUS(s));
}

static void handle(int sig, void (*f)(int, siginfo_t *, void *), int flags) {
    struct sigaction act;
    memset(&act, 0, sizeof act);
    act.sa_sigaction = (sighandler_t)f;
    act.sa_flags = (unsigned long)(SA_SIGINFO | flags);
    sigaction(sig, &act, NULL);
}

static void stopping(void) {
    pid_t child = fork();
    if (child == 0) {
        setpgid(0, 0);
        for (;;)
            pause();
    }
    setpgid(child, child);
    nap(40);
    kill(child, SIGSTOP);
    tell("SIGSTOP", child, WUNTRACED);
    tell("told once", child, WUNTRACED | WNOHANG);
    kill(child, SIGTERM);
    nap(40);
    tell("a stopped one waits", child, WNOHANG);
    kill(child, SIGCONT);
    tell("then", child, 0);

    child = fork();
    if (child == 0) {
        setpgid(0, 0);
        for (;;)
            pause();
    }
    setpgid(child, child);
    kill(child, SIGTSTP);
    tell("SIGTSTP", -child, WUNTRACED);
    kill(child, SIGCONT);
    tell("SIGCONT", child, WCONTINUED);
    kill(child, SIGTTIN);
    tell("SIGTTIN", child, WUNTRACED);
    kill(child, SIGKILL);
    tell("SIGKILL", child, 0);

    /* Nobody would continue the group of an orphan. */
    int fds[2];
    pipe(fds);
    child = fork();
    if (child == 0) {
        setsid();
        raise(SIGTSTP);
        write(fds[1], "went on", 7);
        _exit(0);
    }
    char text[8] = "";
    read(fds[0], text, 7);
    printf("orphan: %s\n", text);
    tell("orphan", child, WUNTRACED);

    /* The end of the parent orphans a stopped group, which gets SIGHUP. */
    pid_t middle = fork();
    if (middle == 0) {
        setpgid(0, 0);
        pid_t last = fork();
        if (last == 0) {
            setpgid(0, 0);
            signal(SIGHUP, on_signal);
            raise(SIGSTOP);
            sprintf(text, "hup %d", count);
            write(fds[1], text, 5);
            _exit(0);
        }
        waitpid(last, NULL, WUNTRACED);
        _exit(0);
    }
    waitpid(middle, NULL, 0);
    read(fds[0], text, 5);
    text[5] = 0;
    printf("left behind: %s\n", text);
    close(fds[0]);
    close(fds[1]);
}

/* Sends sig to the parent after ms, once or again until it is killed. */
static pid_t later(int sig, long ms) {
    pid_t child = fork();
    if (child == 0) {
        nap(ms);
        kill(getppid(), sig);
        _exit(0);
    }
    return child;
}

static void restarting(void) {
    int fds[2];
    char c = 0;
    pipe(fds);
    count = 0;
    signal(SIGUSR1, on_signal);
    pid_t child = fork();
    if (child == 0) {
        nap(40);
        kill(getppid(), SIGUSR1);
        nap(60);
        write(fds[1], "x", 1);
        _exit(0);
    }
    long n = read(fds[0], &c, 1);
    printf("SA_RESTART: read %ld '%c', %d signal\n", n, c, count);
    waitpid(child, NULL, 0);
    siginterrupt(SIGUSR1, 1);
    child = later(SIGUSR1, 40);
    n = read(fds[0], &c, 1);
    printf("without: %s\n", why(n));
    waitpid(child, NULL, 0);

    /* Never started again after a handler. */
    siginterrupt(SIGUSR1, 0);
    child = later(SIGUSR1, 40);
    struct timespec t = {2, 0};
    printf("nanosleep: %s\n", why(nanosleep(&t, NULL)));
    waitpid(child, NULL, 0);
    child = later(SIGUSR1, 40);
    struct pollfd p;
    p.fd = fds[0];
    p.events = POLLIN;
    printf("poll: %s\n", why(poll(&p, 1, 2000)));
    waitpid(child, NULL, 0);

    /* A stop is not a handler: the call goes on, to the same end. */
    child = fork();
    if (child == 0) {
        setpgid(0, 0);
        long start = now();
        struct timespec s = {0, 300000000};
        int r = nanosleep(&s, NULL);
        long took = now() - start;
        _exit(r == 0 && took >= 300 && took < 420 ? 7 : 1);
    }
    setpgid(child, child);
    nap(60);
    kill(child, SIGSTOP);
    tell("asleep", child, WUNTRACED);
    nap(100);
    kill(child, SIGCONT);
    tell("slept its time", child, 0);
    child = fork();
    if (child == 0) {
        setpgid(0, 0);
        c = 0;
        n = read(fds[0], &c, 1);
        _exit(n == 1 && c == 'y' ? 8 : 1);
    }
    setpgid(child, child);
    nap(40);
    kill(child, SIGSTOP);
    tell("reading", child, WUNTRACED);
    kill(child, SIGCONT);
    nap(40);
    write(fds[1], "y", 1);
    tell("read on", child, 0);
    close(fds[0]);
    close(fds[1]);
}

static void informing(void) {
    handle(SIGUSR2, on_info, 0);
    count = 0;
    raise(SIGUSR2);
    printf("from me: %d, code %d\n", from == getpid(), code);

    handle(SIGCHLD, on_info, 0);
    pid_t child = fork();
    if (child == 0)
        _exit(9);
    while (waitpid(child, NULL, 0) < 0)
        ;
    printf("SIGCHLD: %d, code %d, status %d\n", from == child, code, value);
    child = fork();
    if (child == 0) {
        setpgid(0, 0);
        for (;;)
            pause();
    }
    setpgid(child, child);
    count = 0;
    kill(child, SIGSTOP);
    while (waitpid(child, NULL, WUNTRACED) < 0)
        ;
    printf("stopped: code %d, status %d\n", code, value);
    handle(SIGCHLD, on_info, SA_NOCLDSTOP);
    count = 0;
    kill(child, SIGCONT);
    nap(40);
    kill(child, SIGSTOP);
    nap(40);
    printf("SA_NOCLDSTOP: %d\n", count);
    kill(child, SIGKILL);
    while (waitpid(child, NULL, 0) < 0)
        ;
    printf("killed: code %d, status %d\n", code, value);

    signal(SIGCHLD, SIG_DFL);
    child = fork();
    if (child == 0) {
        handle(SIGSEGV, on_fault, 0);
        int *bad = (int *)(void *)12345;
        *bad = 1;
        _exit(1);
    }
    tell("a fault at 12345", child, 0);
    signal(SIGCHLD, SIG_IGN);
    child = fork();
    if (child == 0)
        _exit(1);
    printf("no zombies: %s\n", why(waitpid(child, NULL, 0)));
    signal(SIGCHLD, SIG_DFL);

    sigset_t set, old;
    sigemptyset(&set);
    sigaddset(&set, SIGUSR2);
    sigprocmask(SIG_BLOCK, &set, &old);
    raise(SIGUSR2);
    sigpending(&set);
    printf("pending: %d %d\n", sigismember(&set, SIGUSR2), sigismember(&set, SIGUSR1));
    sigprocmask(SIG_SETMASK, &old, NULL);
    sigpending(&set);
    printf("pending: %d\n", sigismember(&set, SIGUSR2));
}

static void sessions(void) {
    printf("leader: %d %d\n", getsid(0) == getpid(), tcgetsid(0) == getpid());
    printf("setsid: %s\n", why(setsid()));
    printf("setpgid of a leader: %s\n", why(setpgid(0, 0)));
    pid_t child = fork();
    if (child == 0) {
        char *argv[] = {"sh", "wait", NULL};   /* this program again */
        execv("/bin/sh", argv);
        _exit(1);
    }
    nap(100);
    printf("setpgid after a program: %s\n", why(setpgid(child, child)));
    kill(child, SIGKILL);
    waitpid(child, NULL, 0);
    child = fork();
    if (child == 0) {
        int fresh = setsid() == getpid() && getpgrp() == getpid();
        printf("a new session: %d, terminal: %s\n", fresh, why(tcgetpgrp(0)));
        printf("the terminal of another: %s\n", why(ioctl(0, TIOCSCTTY, NULL)));
        printf("its group: %s\n", why(setpgid(0, getppid())));
        fflush(stdout);
        _exit(0);
    }
    waitpid(child, NULL, 0);

    /* The background. */
    child = fork();
    if (child == 0) {
        char c[4];
        struct termios t;
        setpgid(0, 0);
        read(0, c, 4);            /* SIGTTIN */
        tcgetattr(0, &t);
        t.c_lflag |= TOSTOP;
        signal(SIGTTOU, SIG_IGN);
        tcsetattr(0, TCSANOW, &t);
        signal(SIGTTOU, SIG_DFL);
        nap(120);                 /* and is in the background again */
        write(1, "shown late\n", 11);
        signal(SIGTTIN, SIG_IGN);
        printf("reading behind: %s\n", why(read(0, c, 4)));
        fflush(stdout);
        _exit(0);
    }
    setpgid(child, child);
    tell("read in the background", child, WUNTRACED);
    tcsetpgrp(0, child);
    kill(child, SIGCONT);         /* it reads the line */
    nap(60);
    signal(SIGTTOU, SIG_IGN);
    tcsetpgrp(0, getpgrp());
    signal(SIGTTOU, SIG_DFL);
    tell("write with TOSTOP", child, WUNTRACED);
    struct termios t;
    tcgetattr(0, &t);
    t.c_lflag &= ~TOSTOP;
    tcsetattr(0, TCSANOW, &t);
    kill(child, SIGCONT);
    tell("without", child, 0);
    child = fork();
    if (child == 0) {
        setpgid(0, 0);
        tcsetpgrp(0, getpgrp());
        _exit(0);
    }
    setpgid(child, child);
    tell("tcsetpgrp in the background", child, WUNTRACED);
    kill(child, SIGKILL);
    waitpid(child, NULL, 0);
    printf("a group of nobody: %s\n", why(tcsetpgrp(0, 999)));
}

int main(int argc, char **argv) {
    (void)argv;
    while (argc > 1)
        pause();
    stopping();
    restarting();
    informing();
    sessions();
    return 0;
}
