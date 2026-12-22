/* slow.c: what others do while a process waits for the disk (ADR-0087). A
   child counts in memory that it shares, without a call, while the parent
   reads a file that is not in the cache. Then two processes that read all the
   time, one that calls the kernel for little, and one that is killed while it
   waits. */
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define BLOCK 2187
#define BLOCKS 100                /* more than the cache holds */

static volatile long *shared;
static char buf[BLOCK];

/* Reads an octet of each block, so that most of the time goes to the disk: 1 if
   they are right. */
static int read_some(void) {
    int good = 1;
    int fd = open("/big", O_RDONLY);
    for (int b = 0; b < BLOCKS; b++) {
        lseek(fd, b * BLOCK, SEEK_SET);
        if (read(fd, buf, 1) != 1 || buf[0] != b)
            good = 0;
    }
    close(fd);
    return good;
}

/* Reads the file n times: 1 if every octet is right. */
static int read_all(int n) {
    int good = 1;
    while (n-- > 0) {
        int fd = open("/big", O_RDONLY);
        for (int b = 0; b < BLOCKS; b++) {
            if (read(fd, buf, BLOCK) != BLOCK || buf[0] != b || buf[BLOCK - 1] != b)
                good = 0;
        }
        close(fd);
    }
    return good;
}

static long now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000 + t.tv_nsec / 1000;
}

static void wait_ms(long n) {
    struct timespec t = {0, 1000000 * n};
    nanosleep(&t, NULL);
}

int main(void) {
    shared = mmap(NULL, BLOCK, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    int fd = open("/big", O_WRONLY | O_CREAT, 0644);
    for (int b = 0; b < BLOCKS; b++) {
        memset(buf, b, BLOCK);
        write(fd, buf, BLOCK);
    }
    fsync(fd);
    close(fd);

    long start = now();
    printf("alone: %s\n", read_some() ? "right" : "wrong");
    long alone = now() - start;

    pid_t counts = fork();
    if (counts == 0) {
        for (;;)
            shared[0]++;
    }
    while (shared[0] == 0)
        wait_ms(1);
    long before = shared[0];
    start = now();
    printf("beside a program that counts: %s\n", read_some() ? "right" : "wrong");
    long beside = now() - start;
    long counted = shared[0] - before;
    kill(counts, SIGKILL);
    waitpid(counts, NULL, 0);
    printf("it counted meanwhile: %s\n", counted > 1000 ? "yes" : "no");
    printf("the reader is not held up: %s\n", beside < 3 * alone ? "yes" : "no");

    /* Three that need the kernel: each gets its turn. */
    pid_t pids[3];
    for (int i = 0; i < 3; i++) {
        pids[i] = fork();
        if (pids[i] == 0) {
            if (i < 2)
                _exit(!read_all(3));
            for (;;) {
                getppid();
                shared[1]++;
            }
        }
    }
    int st, good = 1;
    for (int i = 0; i < 2; i++) {
        waitpid(pids[i], &st, 0);
        good = good && st == 0;
    }
    kill(pids[2], SIGKILL);
    waitpid(pids[2], NULL, 0);
    printf("two readers at once: %s\n", good ? "right" : "wrong");
    printf("a third makes calls: %s\n", shared[1] > 600 ? "yes" : "no");

    /* Signals while a process waits for the disk: a handler, then the end. */
    int killed = 0;
    for (int i = 0; i < 20; i++) {
        pid_t pid = fork();
        if (pid == 0)
            for (;;)
                read_all(1);
        wait_ms(i + 1);
        kill(pid, SIGKILL);
        waitpid(pid, &st, 0);
        killed += WIFSIGNALED(st) && WTERMSIG(st) == SIGKILL;
    }
    printf("ended while they read: %d of 20, and the file is %s\n", killed,
           read_all(1) ? "right" : "wrong");
    return 0;
}
