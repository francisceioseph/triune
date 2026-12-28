/* processes.c: /dev/processes, and the time that processes run (ADR-0092). */
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/times.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static char text[4096];

/* All of /dev/processes, read n octets at a time. */
static int table(int n) {
    int fd = open("/dev/processes", O_RDONLY);
    int got = 0;
    int all = 0;
    while ((got = (int)read(fd, text + all, (size_t)n)) > 0)
        all += got;
    close(fd);
    text[all] = 0;
    return got < 0 ? -errno : all;
}

/* Writes the line of pid without what changes from run to run. */
static void show(const char *what, int pid) {
    table(1024);
    for (char *line = strtok(text, "\n"); line != NULL; line = strtok(NULL, "\n")) {
        long v[21];
        char state[2];
        char name[20];
        int n = sscanf(line, "%ld %ld %ld %ld %ld %ld %ld %ld %ld %1s %ld %ld %ld %ld %ld %ld %ld %ld %ld %ld %ld %ld %19s", &v[0], &v[1], &v[2], &v[3],
                       &v[4], &v[5], &v[6], &v[7], &v[8], state, &v[9], &v[10], &v[11], &v[12],
                       &v[13], &v[14], &v[15], &v[16], &v[17], &v[18], &v[19], &v[20], name);
        if (n < 22)
            printf("a wrong line: %s\n", line);
        if (v[0] == pid)
            printf("%s: %d fields, child of %d, group %d, user %ld, terminal %ld, %s, %s memory, name %s\n", what, n,
                   v[1] == getpid(), v[2] == pid, v[5], v[8], state, v[11] > 0 ? "has" : "no", n > 22 ? name : "-");
    }
}

static void work(int ms) {
    clock_t end = clock() + (clock_t)ms * 1000;
    while (clock() < end)
        ;
}

int main(void) {
    show("this one", getpid());
    printf("a small buffer: %d\n", table(10));
    int whole = table(2000);
    printf("in parts: %d\n", table(60) == whole);
    printf("writing: %d\n", open("/dev/processes", O_WRONLY) < 0 || write(3, "x", 1) < 0);

    pid_t pid = fork();
    if (pid == 0) {
        setpgid(0, 0);
        setuid(7);
        sleep(100);
        _exit(0);
    }
    sleep(1);
    show("a sleeper", pid);
    kill(pid, SIGSTOP);
    waitpid(pid, NULL, WUNTRACED);
    show("stopped", pid);
    kill(pid, SIGKILL);
    sleep(1);
    show("over", pid);
    waitpid(pid, NULL, 0);
    show("waited for", pid);

    /* Sleeping takes no time of the processor, and work does. */
    clock_t a = clock();
    sleep(2);
    clock_t b = clock();
    printf("sleep: %d\n", b - a < 200000);
    work(500);
    printf("work: %d\n", clock() - b >= 500000 && clock() - b < 1000000);
    struct tms before, after;
    clock_t t = times(&before);
    pid = fork();
    if (pid == 0) {
        work(700);
        _exit(0);
    }
    waitpid(pid, NULL, 0);
    clock_t u = times(&after);
    long child = after.tms_cutime - before.tms_cutime;
    printf("a child: %d %d %d\n", child >= 70 && child < 100, after.tms_utime - before.tms_utime < 20, u - t >= 70);
    struct rusage r;
    getrusage(RUSAGE_CHILDREN, &r);
    printf("getrusage: %d\n", r.ru_utime.tv_sec * 100 + r.ru_utime.tv_usec / 10000 == after.tms_cutime);
    return 0;
}
