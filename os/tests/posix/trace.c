/* trace.c: /dev/trace, and the counters of a process (ADR-0121). */
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/trace.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static struct trace_record r[20];

static const char *said(long n) {
    return n >= 0 ? "ok" : strerror(errno);
}

static int follow(int fd, long request, long pid) {
    return ioctl(fd, (int)request, (void *)pid);
}

static void nap(int ms) {
    struct timespec t = {0, (long)ms * 1000000};
    nanosleep(&t, NULL);
}

static void caught(int s) {
    (void)s;
}

/* Writes what fd says until nobody is left; first is the process that began. */
static void tell(int fd, int first) {
    long n;
    while ((n = read(fd, r, sizeof r)) > 0) {
        for (int i = 0; i < (int)(n / (long)sizeof r[0]); i++) {
            struct trace_record *x = &r[i];
            printf("%s ", x->pid == first ? "it" : "its child");
            if (x->kind == TRACE_CALL)
                printf("call %d = %s%ld", x->number, x->number == 220 || x->number == 260 ? "a process " : "",
                       x->number == 220 || x->number == 260 ? (long)(x->result > 0) : x->result);
            else if (x->kind == TRACE_SIGNAL)
                printf("signal %d from itself %d, caught %ld", x->number, x->args[0] == x->pid, x->args[1]);
            else
                printf("kind %d number %d", x->kind, x->number);
            if (x->first > 0)
                printf(" [%.*s]", x->first, x->text);
            if (x->second > 0)
                printf(" [%.*s]", x->second, x->text + x->first);
            printf(x->took == -1 ? " no return\n" : x->took < 0 ? " WRONG\n" : "\n");
        }
    }
    printf("read: %s\n", said(n));
}

static void work(int ms) {
    clock_t end = clock() + (clock_t)ms * 1000;
    while (clock() < end)
        ;
}

static void in_order(void) {
    int fd = open("/dev/trace", O_RDONLY | O_NONBLOCK);
    struct pollfd p = {fd, POLLIN, 0};
    printf("nobody yet: %d, %s\n", poll(&p, 1, 0), said(read(fd, r, sizeof r)));
    printf("another request: %s\n", said(follow(fd, 0x7503, 0)));
    printf("no such process: %s\n", said(follow(fd, TRACE_CALLS, 9999)));
    fcntl(fd, F_SETFL, 0);
    fflush(stdout);
    int pid = fork();
    if (pid == 0) {
        signal(SIGUSR1, caught);
        follow(fd, TRACE_CALLS, 0);
        mkdir("/d", 0755);
        rename("/d", "/a name of more than forty-eight octets, which is cut there");
        open("/none", O_RDONLY);
        write(1, "", 0);
        kill(getpid(), SIGUSR1);
        if (fork() == 0)
            _exit(3);
        wait(NULL);
        raise(SIGKILL);
    }
    tell(fd, pid);
    waitpid(pid, NULL, 0);
    printf("after the last: %d, %ld\n", poll(&p, 1, 0), (long)read(fd, r, sizeof r));
    printf("too small: %s\n", said(read(fd, r, 0) < 0 ? -1 : read(fd, r, 100)));
    close(fd);
}

/* A process waits for room, and none of its calls is missed; and goes on when
   nobody watches any more. */
static void full(void) {
    int fd = open("/dev/trace", O_RDONLY);
    int pid = fork();
    if (pid == 0) {
        close(fd);
        fd = open("/dev/trace", O_RDONLY);
        pause();
        _exit(0);
    }
    kill(pid, SIGKILL);
    waitpid(pid, NULL, 0);
    pid = fork();
    if (pid == 0) {
        follow(fd, TRACE_CALLS, 0);
        close(fd);
        for (int i = 0; i < 500; i++)
            getppid();
        _exit(0);
    }
    nap(50);
    int calls = 0;
    int others = 0;
    long n;
    while ((n = read(fd, r, sizeof r)) > 0)
        for (int i = 0; i < (int)(n / (long)sizeof r[0]); i++)
            if (r[i].kind == TRACE_CALL && r[i].number == 173)
                calls++;
            else if (r[i].kind == TRACE_LOST)
                others++;
    waitpid(pid, NULL, 0);
    printf("calls %d, lost %d\n", calls, others);

    pid = fork();
    if (pid == 0) {
        follow(fd, TRACE_CALLS, 0);
        close(fd);
        for (int i = 0; i < 500; i++)
            getppid();
        _exit(4);
    }
    nap(50);
    int status;
    printf("it waits: %d\n", waitpid(pid, &status, WNOHANG));
    close(fd);
    waitpid(pid, &status, 0);
    printf("nobody watches: ended with %d\n", WEXITSTATUS(status));
}

static void who_may(void) {
    int fd[5];
    for (int i = 0; i < 5; i++)
        fd[i] = open("/dev/trace", O_RDONLY);
    printf("the fourth: %s\n", fd[3] >= 0 ? "ok" : "no");
    printf("the fifth: %s\n", said(fd[4]));
    int pid = fork();
    if (pid == 0) {
        pause();
        _exit(0);
    }
    printf("root: %s\n", said(follow(fd[0], TRACE_CALLS, pid)));
    printf("another trace: %s\n", said(follow(fd[1], TRACE_CALLS, pid)));
    printf("the same: %s\n", said(follow(fd[0], TRACE_SAMPLES, pid)));
    fflush(stdout);
    if (fork() == 0) {
        setuid(1000);
        printf("a user, of root's: %s\n", said(follow(fd[1], TRACE_CALLS, 1)));
        printf("a user, itself: %s\n", said(follow(fd[1], TRACE_SAMPLES, 0)));
        fflush(stdout);
        _exit(0);
    }
    wait(NULL);
    kill(pid, SIGKILL);
    waitpid(pid, NULL, 0);
    for (int i = 0; i < 4; i++)
        close(fd[i]);

    /* A program that runs as root for a user is not for the user to watch. */
    chmod("/bin/sh", 04755);
    for (int user = 0; user < 2; user++) {
        fflush(stdout);
        if (fork() == 0) {
            if (user)
                setuid(1000);
            int t = open("/dev/trace", O_RDONLY | O_CLOEXEC);
            pid = fork();
            if (pid == 0) {
                follow(t, TRACE_CALLS, 0);
                execl("/bin/sh", "sh", "quiet", (char *)0);
            }
            int ends = 0;
            int last = 0;
            long n;
            while ((n = read(t, r, sizeof r)) > 0) {
                for (int i = 0; i < (int)(n / (long)sizeof r[0]); i++) {
                    ends += r[i].kind == TRACE_CALL && r[i].number == 94;
                    last = r[i].number;
                }
            }
            wait(NULL);
            printf("set-uid, watched by %s: %d calls of exit, last %d\n", user ? "a user" : "root", ends, last);
            fflush(stdout);
            _exit(0);
        }
        wait(NULL);
    }
}

static void samples(void) {
    int fd = open("/dev/trace", O_RDONLY);
    int pid = fork();
    if (pid == 0) {
        follow(fd, TRACE_SAMPLES, 0);
        work(300);
        _exit(0);
    }
    int found = 0;
    int wrong = 0;
    long n;
    while ((n = read(fd, r, sizeof r)) > 0)
        for (int i = 0; i < (int)(n / (long)sizeof r[0]); i++)
            if (r[i].kind == TRACE_SAMPLE) {
                found++;
                if (r[i].args[0] < 1162261467 || r[i].first != 2 || memcmp(r[i].text, "sh", 2) != 0)
                    wrong++;
            } else if (r[i].kind != TRACE_END)
                wrong++;
    waitpid(pid, NULL, 0);
    printf("samples: %s, wrong %d\n", found >= 10 && found <= 30 ? "as many as expected" : "too many or few", wrong);
}

static void counters(void) {
    struct rusage a, b;
    getrusage(RUSAGE_SELF, &a);
    nap(1);
    nap(1);
    int fd = open("/f", O_RDWR | O_CREAT, 0644);
    write(fd, "x", 1);
    fsync(fd);
    getrusage(RUSAGE_SELF, &b);
    printf("waits %s, blocks written %s\n", b.ru_nvcsw - a.ru_nvcsw >= 2 ? "count" : "no",
           b.ru_oublock > a.ru_oublock ? "count" : "no");
    /* More than there are harts take them from each other. */
    for (int i = 0; i < 5; i++)
        if (fork() == 0) {
            work(100);
            _exit(0);
        }
    work(100);
    getrusage(RUSAGE_SELF, &a);
    printf("turns %s\n", a.ru_nivcsw > b.ru_nivcsw ? "count" : "no");
    while (wait(NULL) > 0)
        ;
    getrusage(RUSAGE_CHILDREN, &a);
    printf("of children %s\n", a.ru_nvcsw > 0 ? "count" : "no");
}

int main(int argc, char **argv) {
    if (argc > 1 && strcmp(argv[1], "quiet") == 0)
        return 0;
    in_order();
    full();
    who_may();
    samples();
    counters();
    return 0;
}
