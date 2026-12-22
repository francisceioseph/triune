/* Signals and process groups (ADR-0045), checked from C. */
#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

static volatile int got;
static volatile int count;

static void on_signal(int sig) {
    got = sig;
    count++;
}

/* Reports how child pid ended. */
static void reap(const char *what, pid_t pid) {
    int status = 0;
    waitpid(pid, &status, 0);
    if (WIFSIGNALED(status))
        printf("%s: signal %d\n", what, WTERMSIG(status));
    else
        printf("%s: exit %d\n", what, WEXITSTATUS(status));
}

int main(void) {
    signal(SIGUSR1, on_signal);
    raise(SIGUSR1);
    printf("handled: %d, count %d\n", got, count);

    sigset_t set, old;
    sigemptyset(&set);
    sigaddset(&set, SIGUSR1);
    sigprocmask(SIG_BLOCK, &set, &old);
    raise(SIGUSR1);
    printf("blocked: count %d\n", count);
    sigprocmask(SIG_SETMASK, &old, NULL);
    printf("unblocked: count %d\n", count);

    signal(SIGUSR2, SIG_IGN);
    raise(SIGUSR2);
    printf("ignored: alive\n");
    printf("SIGKILL cannot be caught: %d %s\n", (int)(signal(SIGKILL, on_signal) == SIG_ERR), strerror(errno));

    got = 0;
    signal(SIGALRM, on_signal);
    alarm(1);
    pause();
    printf("alarm: %d\n", got);

    int fds[2];
    pipe(fds);
    got = 0;
    siginterrupt(SIGALRM, 1);
    alarm(1);
    char c;
    long n = read(fds[0], &c, 1);
    printf("read interrupted: %ld %s, by %d\n", n, strerror(errno), got);

    close(fds[0]);
    signal(SIGPIPE, on_signal);
    got = 0;
    n = write(fds[1], "x", 1);
    printf("broken pipe: %ld %s, signal %d\n", n, strerror(errno), got);
    close(fds[1]);

    pid_t child = fork();
    if (child == 0) {
        for (;;)
            pause();
    }
    kill(child, SIGTERM);
    reap("terminated", child);

    int ready[2];
    pipe(ready);
    child = fork();
    if (child == 0) {
        signal(SIGTERM, SIG_IGN);
        write(ready[1], "r", 1);
        sleep(1);
        _exit(3);
    }
    read(ready[0], &c, 1);
    kill(child, SIGTERM);
    reap("ignoring TERM", child);

    printf("group of me: %d\n", getpgrp() == getpgid(0));
    pid_t a = fork();
    if (a == 0) {
        setpgid(0, 0);
        for (;;)
            pause();
    }
    setpgid(a, a);
    pid_t b = fork();
    if (b == 0) {
        setpgid(0, a);
        for (;;)
            pause();
    }
    setpgid(b, a);
    printf("same group: %d\n", getpgid(b) == a);
    killpg(a, SIGTERM);
    reap("group a", a);
    reap("group b", b);
    printf("no such group: %d %s\n", killpg(999, SIGINT), strerror(errno));
    printf("setpgid of a stranger: %d %s\n", setpgid(1, 1), strerror(errno));
    printf("foreground: %d\n", tcgetpgrp(0) == getpid());
    printf("set foreground: %d, now %d\n", tcsetpgrp(0, getpgrp()), tcgetpgrp(0) == getpgrp());
    return 0;
}
