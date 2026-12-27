/* nice.c: how the time of one hart is shared (ADR-0113). */
#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <sys/resource.h>
#include <sys/times.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static long now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

/* Two processes that count, for a while: how much the first did, in hundredths
   of what both did. */
static int share(int a, int b) {
    int p[2];
    long n[2];
    pipe(p);
    long end = now() + 2000;
    for (int i = 0; i < 2; i++) {
        if (fork() == 0) {
            long c[2] = {i, 0};
            setpriority(PRIO_PROCESS, 0, i == 0 ? a : b);
            while (now() < end)
                c[1]++;
            write(p[1], c, sizeof(c));
            _exit(0);
        }
    }
    for (int i = 0; i < 2; i++) {
        long c[2];
        read(p[0], c, sizeof(c));
        n[c[0]] = c[1];
        wait(NULL);
    }
    close(p[0]);
    close(p[1]);
    return (int)(n[0] * 100 / (n[0] + n[1]));
}

static void near(const char *what, int got, int want) {
    printf("%s: %s\n", what, got > want - 4 && got < want + 4 ? "as expected" : "wrong");
    if (got <= want - 4 || got >= want + 4)
        printf("  %d, and not %d\n", got, want);
}

int main(void) {
    printf("harts: %ld\n", sysconf(_SC_NPROCESSORS_ONLN));
    near("the same", share(0, 0), 50);
    near("both nice", share(10, 10), 50);
    near("nicer by 5", share(5, 0), 25);
    near("less nice by 5", share(-5, 0), 75);

    /* One that sleeps gets its turn at once, though others never stop. */
    pid_t busy[3];
    for (int i = 0; i < 3; i++) {
        busy[i] = fork();
        if (busy[i] == 0)
            for (;;)
                ;
    }
    long worst = 0;
    for (int i = 0; i < 20; i++) {
        struct timespec t = {0, 30000000};
        long from = now();
        nanosleep(&t, NULL);
        long late = now() - from - 30;
        worst = late > worst ? late : worst;
    }
    printf("late by a turn at most: %d\n", worst <= 25);
    if (worst > 25)
        printf("  %ld ms\n", worst);

    errno = 0;
    printf("nice: %d", nice(3));
    printf(" %d %d", nice(100), getpriority(PRIO_PROCESS, 0));
    printf(" %d\n", nice(-39));
    setpriority(PRIO_PROCESS, 0, 0);
    printf("of a child: %d", setpriority(PRIO_PROCESS, (id_t)busy[0], 7));
    printf(" %d\n", getpriority(PRIO_PROCESS, (id_t)busy[0]));
    printf("of the group, the least: %d\n", getpriority(PRIO_PGRP, 0));
    printf("of nobody: %d", getpriority(PRIO_PROCESS, 999));
    printf(" %d\n", errno == ESRCH);
    printf("of what: %d", setpriority(5, 0, 0));
    printf(" %d\n", errno == EINVAL);
    pid_t pid = fork();
    if (pid == 0) {
        nice(4);
        setuid(7);
        printf("a user: %d", setpriority(PRIO_PROCESS, 0, 3));
        printf(" %d", errno == EACCES);
        printf(" %d", nice(-1));
        printf(" %d", errno == EPERM);
        printf(" %d", setpriority(PRIO_PROCESS, (id_t)busy[1], 9));
        printf(" %d", errno == EPERM);
        printf(" %d\n", nice(1));
        fflush(stdout);
        _exit(0);
    }
    waitpid(pid, NULL, 0);
    for (int i = 0; i < 3; i++) {
        kill(busy[i], SIGKILL);
        waitpid(busy[i], NULL, 0);
    }
    return 0;
}
