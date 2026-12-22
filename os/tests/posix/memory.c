/* memory.c: pages given when they are touched, and copied when they are
   written (ADR-0080). */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/sysinfo.h>
#include <sys/wait.h>
#include <unistd.h>

#define PAGE 2187

static char data[3 * PAGE] = "as it was";

static long faults(void) {
    struct rusage r;
    getrusage(RUSAGE_SELF, &r);
    return r.ru_minflt;
}

/* The pages that nothing needs. */
static long unused(void) {
    struct sysinfo s;
    sysinfo(&s);
    return (long)(s.freeram + s.bufferram);
}

/* Whole pages at the end of the heap. */
static char *pages(long n) {
    long at = (long)sbrk(0);
    sbrk((PAGE - at % PAGE) % PAGE);
    return sbrk(n * PAGE);
}

static int run(const char *path) {
    pid_t pid = fork();
    if (pid == 0) {
        char *argv[2] = {(char *)path, NULL};
        execv(path, argv);
        _exit(100 + errno);
    }
    int st;
    waitpid(pid, &st, 0);
    return WIFSIGNALED(st) ? -WTERMSIG(st) : WEXITSTATUS(st);
}

static void copies(void) {
    faults();                     /* what it touches itself */
    char *heap = pages(0);
    long before = faults();
    sbrk(200 * PAGE);
    long made = faults();
    for (int i = 0; i < 200; i++)
        heap[i * PAGE] = (char)i;
    long after = faults();
    printf("200 pages of heap: %ld faults, then %ld\n", made - before, after - made);
    fflush(stdout);
    if (fork() == 0) {
        faults();                 /* its own copy of the stack's page */
        before = faults();
        int sum = 0;
        for (int i = 0; i < 200; i++)
            sum += heap[i * PAGE];
        heap[0] = 100;
        heap[7 * PAGE] = 100;
        heap[199 * PAGE] = 100;
        long after = faults();
        printf("child: sum %d, %ld pages copied, ", sum, after - before);
        printf("%d %d %d\n", heap[0], heap[7 * PAGE], heap[199 * PAGE]);
        fflush(stdout);
        _exit(0);
    }
    wait(NULL);
    printf("parent: %d %d %d\n", heap[0], heap[7 * PAGE], heap[199 * PAGE]);
    fflush(stdout);
    /* The parent writes while the child reads. */
    int go[2];
    pipe(go);
    if (fork() == 0) {
        char c;
        read(go[0], &c, 1);
        printf("child, after the parent wrote: %d %s\n", heap[PAGE], data);
        fflush(stdout);
        _exit(0);
    }
    heap[PAGE] = 55;
    strcpy(data, "changed");
    write(go[1], "x", 1);
    wait(NULL);
    printf("parent: %d %s\n", heap[PAGE], data);
    close(go[0]);
    close(go[1]);
    sbrk(-200 * PAGE);
}

/* The kernel writes to pages not touched yet, and to shared ones. */
static void calls(void) {
    int fd = open("/file", O_RDWR | O_CREAT, 0644);
    char *heap = pages(3);
    memset(heap, 'a', 3 * PAGE);
    write(fd, heap, 3 * PAGE);
    sbrk(-3 * PAGE);
    heap = pages(4);
    lseek(fd, 0, SEEK_SET);
    long n = read(fd, heap + 100, 3 * PAGE);
    printf("read to new pages: %ld, %d %c %c %d\n", n, heap[99], heap[100], heap[3 * PAGE + 99],
           heap[3 * PAGE + 100]);
    fflush(stdout);
    if (fork() == 0) {
        lseek(fd, 0, SEEK_SET);
        memset(heap, 'b', 4 * PAGE);
        lseek(fd, 0, SEEK_SET);
        read(fd, heap + PAGE, 5);
        printf("child: %.7s\n", heap + PAGE);
        fflush(stdout);
        _exit(0);
    }
    wait(NULL);
    printf("parent: %.3s\n", heap + PAGE);
    n = read(fd, (char *)copies, 10);
    printf("read to the text: %ld %s\n", n, strerror(errno));
    sbrk(-4 * PAGE);
    close(fd);
    unlink("/file");
}

/* All the memory there is, promised and then used. */
static void all(void) {
    char *heap = pages(0);
    long n = 0;
    while (sbrk(PAGE) != (void *)-1)
        n++;
    printf("brk: %s, %s\n", n > 1000 ? "over 1000 pages" : "few pages", strerror(errno));
    pid_t pid = fork();
    printf("fork: %d %s\n", pid, strerror(errno));
    int fds[2] = {0, 0};
    int r = 0;
    while (r == 0 && fds[0] < 12)
        r = pipe(fds);
    printf("pipe: %d %s\n", r, strerror(errno));
    for (long i = 0; i < n; i++)
        heap[i * PAGE] = 1;
    long sum = 0;
    for (long i = 0; i < n; i++)
        sum += heap[i * PAGE];
    printf("every page is there: %d\n", sum == n);
    for (int fd = 3; fd < 16; fd++)
        close(fd);
    sbrk(-n * PAGE);
    fflush(stdout);
}

/* How many pages the heap can grow by. */
static long most(void) {
    long n = 0;
    while (sbrk(PAGE) != (void *)-1)
        n++;
    sbrk(-n * PAGE);
    return n;
}

static void copy(const char *from, const char *to) {
    char buf[500];
    int in = open(from, O_RDONLY);
    int out = open(to, O_WRONLY | O_CREAT | O_TRUNC, 0755);
    long n;
    while ((n = read(in, buf, sizeof buf)) > 0)
        write(out, buf, (size_t)n);
    close(in);
    close(out);
}

static void programs(void) {
    copy("/bin/true", "/prog");
    printf("a program: %d", run("/prog"));
    copy("/bin/false", "/prog");
    printf(", and another in its file: %d\n", run("/prog"));
    int fd = open("/prog", O_WRONLY);
    printf("a program open to be written: %s\n", strerror(run("/prog") - 100));
    close(fd);
    fd = open("/bin/sh", O_WRONLY);
    printf("a program that runs, opened to be written: %d %s\n", fd, strerror(errno));
    fd = open("/bin/sh", O_RDONLY);
    printf("to be read: %s\n", fd >= 0 ? "yes" : "no");
    close(fd);
    unlink("/prog");
    printf("a page that cannot be read: signal %d\n", -run("/bin/bad"));
}

int main(void) {
    run("/bin/true");
    copies();
    calls();
    fflush(stdout);
    /* In a child, since a process keeps its page tables until it ends; and
       twice, since the first round reads pages of this very program. */
    long before = 0;
    most();
    long promised = most();
    for (int round = 0; round < 2; round++) {
        before = unused();
        if (fork() == 0) {
            if (round > 0) {
                close(1);
                open("/dev/null", O_WRONLY);
            }
            all();
            programs();
            fflush(stdout);
            _exit(0);
        }
        wait(NULL);
        for (int i = 0; i < 60; i++)
            run("/bin/true");
    }
    before = before - unused();
    printf("pages lost: %ld, promises lost: %ld\n", before, promised - most());
    return 0;
}
