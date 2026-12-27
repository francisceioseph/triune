/* harts.c: processes on three harts at once (ADR-0113). */
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void rest(long ms) {
    struct timespec t = {0, ms * 1000000};
    nanosleep(&t, NULL);
}

static long now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static int count(int n) {
    volatile int sum = 0;
    for (int i = 0; i < n; i++)
        sum = sum + i % 7;
    return sum;
}

/* n processes that each count as much: how long until all are done. */
static long together(int n) {
    long from = now();
    for (int i = 0; i < n; i++) {
        if (fork() == 0)
            _exit(count(60000) == 0);
    }
    int status;
    int bad = 0;
    for (int i = 0; i < n; i++) {
        wait(&status);
        bad += status != 0;
    }
    if (bad)
        printf("a wrong end\n");
    return now() - from;
}

/* Memory that was shared by fork: each process writes its own, all at once. */
static void copies(void) {
    static int a[20000];
    int bad = 0;
    for (int round = 0; round < 5; round++) {
        for (int i = 0; i < 20000; i++)
            a[i] = round;
        pid_t pid[4];
        for (int k = 0; k < 4; k++) {
            pid[k] = fork();
            if (pid[k] == 0) {
                int wrong = 0;
                for (int i = 0; i < 20000; i += 100)
                    a[i] = a[i] + 10 * (k + 1);
                for (int i = 0; i < 20000; i += 100)
                    wrong += a[i] != round + 10 * (k + 1) || a[i + 1] != round;
                _exit(wrong != 0);
            }
            /* The parent goes on writing, and children must not see it. */
            for (int i = 1; i < 20000; i += 100)
                a[i] = round;
            for (int i = 50; i < 20000; i += 100)
                a[i] = -1;
        }
        for (int k = 0; k < 4; k++) {
            int status;
            waitpid(pid[k], &status, 0);
            bad += status != 0;
        }
        for (int i = 0; i < 20000; i += 100)
            bad += a[i] != round || a[i + 50] != -1;
    }
    printf("copies: %d wrong\n", bad);
}

/* Shared memory: what one hart writes, the others see. */
static void shared(void) {
    volatile int *m = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    pid_t pid = fork();
    if (pid == 0) {
        for (int i = 1; i <= 200; i++) {
            while (m[0] != i)
                ;
            m[1] = i;
        }
        _exit(0);
    }
    long from = now();
    for (int i = 1; i <= 200; i++) {
        m[0] = i;
        while (m[1] != i)
            ;
    }
    printf("shared memory: %d", now() - from < 200);
    int status;
    waitpid(pid, &status, 0);
    printf(" %d\n", status);
}

/* A process that computes is stopped by a signal at once. */
static void signals(void) {
    long worst = 0;
    int bad = 0;
    for (int i = 0; i < 10; i++) {
        pid_t pid = fork();
        if (pid == 0)
            for (;;)
                ;
        rest(5);
        long from = now();
        kill(pid, i % 2 == 0 ? SIGKILL : SIGTERM);
        int status;
        waitpid(pid, &status, 0);
        bad += WTERMSIG(status) != (i % 2 == 0 ? SIGKILL : SIGTERM);
        worst = now() - from > worst ? now() - from : worst;
    }
    printf("signals: %d wrong, %s\n", bad, worst <= 40 ? "at once" : "late");
    if (worst > 40)
        printf("  %ld ms\n", worst);
}

/* Real numbers go with a process from hart to hart. */
static void reals(void) {
    int bad = 0;
    for (int k = 0; k < 5; k++) {
        if (fork() == 0) {
            __tdouble x = (__tdouble)k;
            for (int i = 0; i < 3000; i++) {
                x = x + 1.0t;
                if (i % 100 == 0)
                    rest(1);
            }
            _exit(x != (__tdouble)(k + 3000));
        }
    }
    for (int k = 0; k < 5; k++) {
        int status;
        wait(&status);
        bad += status != 0;
    }
    printf("real numbers: %d wrong\n", bad);
}

/* Many short processes, pipes and files, on all harts. */
static void crowd(void) {
    int bad = 0;
    for (int k = 0; k < 6; k++) {
        if (fork() == 0) {
            char name[30];
            char text[200];
            int wrong = 0;
            sprintf(name, "/crowd%d", k);
            for (int round = 0; round < 6; round++) {
                int p[2];
                pipe(p);
                pid_t pid = fork();
                if (pid == 0) {
                    memset(text, 'a' + k, sizeof(text));
                    for (int i = 0; i < 10; i++)
                        write(p[1], text, sizeof(text));
                    _exit(0);
                }
                close(p[1]);
                int fd = open(name, O_RDWR | O_CREAT | O_TRUNC, 0600);
                int n;
                int all = 0;
                while ((n = (int)read(p[0], text, sizeof(text))) > 0) {
                    write(fd, text, (size_t)n);
                    all += n;
                }
                close(p[0]);
                lseek(fd, 0, SEEK_SET);
                while ((n = (int)read(fd, text, sizeof(text))) > 0) {
                    for (int i = 0; i < n; i++)
                        wrong += text[i] != 'a' + k;
                    all -= n;
                }
                close(fd);
                wrong += all != 0;
                waitpid(pid, NULL, 0);
            }
            unlink(name);
            _exit(wrong != 0);
        }
    }
    for (int k = 0; k < 6; k++) {
        int status;
        wait(&status);
        bad += status != 0;
    }
    printf("a crowd: %d wrong\n", bad);
}

int main(void) {
    printf("harts: %ld\n", sysconf(_SC_NPROCESSORS_ONLN));
    long one = together(1);
    long three = together(3);
    long six = together(6);
    printf("three at once: %s\n", three < one * 13 / 10 ? "as fast as one" : "slow");
    printf("six: %s\n", six > one * 17 / 10 && six < one * 25 / 10 ? "twice as long" : "wrong");
    if (three >= one * 13 / 10 || six <= one * 17 / 10 || six >= one * 25 / 10)
        printf("  %ld, %ld and %ld ms\n", one, three, six);
    copies();
    shared();
    signals();
    reals();
    crowd();
    return 0;
}
