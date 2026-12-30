/* mmap.c: files and shared memory in the memory of processes, protection, and
   posix_spawn (ADR-0082). */
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/sysinfo.h>
#include <sys/wait.h>
#include <unistd.h>

#define PAGE 2187

static const char *why(int failed) {
    return failed ? strerror(errno) : "ok";
}

/* How a child that runs f ends. */
static int end_of(void (*f)(void)) {
    fflush(stdout);
    pid_t pid = fork();
    if (pid == 0) {
        f();
        _exit(0);
    }
    int st;
    waitpid(pid, &st, 0);
    return WIFSIGNALED(st) ? -WTERMSIG(st) : WEXITSTATUS(st);
}

static char *map;

static void read_third(void) {
    _exit(map[2 * PAGE]);
}

static void write_first(void) {
    map[0] = 'w';
}

static void run_first(void) {
    ((void (*)(void))(__tword)map)();
}

static void memory(void) {
    map = mmap(NULL, 3 * PAGE, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    char *own = mmap(NULL, 100, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    map[5] = 'a';
    own[5] = 'a';
    if (fork() == 0) {
        map[5] = 'b';
        map[2 * PAGE + 1] = 'c';
        own[5] = 'b';
        _exit(0);
    }
    wait(NULL);
    printf("shared %c %c, own %c\n", map[5], map[2 * PAGE + 1], own[5]);
    munmap(map, PAGE);
    printf("after unmapping the first page: %c, the first: signal %d\n", map[2 * PAGE + 1],
           -end_of(write_first));
    munmap(map + PAGE, 2 * PAGE);
    munmap(own, 100);
}

static void files(void) {
    int fd = open("/f", O_RDWR | O_CREAT, 0644);
    static char text[2 * PAGE + 10];
    memset(text, 'x', sizeof text);
    write(fd, text, sizeof text);
    map = mmap(NULL, 3 * PAGE, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    char *own = mmap(NULL, PAGE, PROT_READ | PROT_WRITE, MAP_PRIVATE, fd, PAGE);
    char buf[8] = "";
    map[0] = 'm';
    lseek(fd, 0, SEEK_SET);
    read(fd, buf, 3);
    printf("read sees the mapping: %s\n", buf);
    lseek(fd, PAGE - 1, SEEK_SET);
    write(fd, "12", 2);
    printf("the mapping sees write: %c %c\n", map[PAGE - 1], map[PAGE]);
    own[1] = 'p';
    printf("private: %c %c, shared: %c\n", own[0], own[1], map[PAGE + 1]);
    printf("past the end, in its page: %d\n", map[2 * PAGE + 10]);
    ftruncate(fd, 2 * PAGE);
    printf("a page that the file lost: signal %d\n", -end_of(read_third));
    ftruncate(fd, 3 * PAGE);
    printf("and has again: %d\n", map[2 * PAGE]);
    *(__tryte *)(map + 1) = 1000;
    printf("msync of no octet: %s, ", why(msync(map, PAGE, MS_SYNC) < 0));
    map[1] = 'y';
    printf("of octets: %s\n", why(msync(map, 3 * PAGE, MS_SYNC) < 0));
    if (fork() == 0) {
        map[2] = 'z';             /* the end of the process writes it */
        _exit(0);
    }
    wait(NULL);
    close(fd);
    unlink("/hole");
    fd = open("/hole", O_RDWR | O_CREAT, 0644);
    ftruncate(fd, 2 * PAGE);
    char *hole = mmap(NULL, 2 * PAGE, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    close(fd);
    hole[PAGE] = 'h';
    munmap(hole, 2 * PAGE);
    munmap(map, 3 * PAGE);
    munmap(own, PAGE);
    fd = open("/f", O_RDONLY);
    read(fd, buf, 4);
    printf("on the disk: %s, ", buf);
    void *m = mmap(NULL, PAGE, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    printf("to write a file open to read: %s\n", why(m == MAP_FAILED));
    close(fd);
    fd = open("/hole", O_RDONLY);
    lseek(fd, PAGE - 1, SEEK_SET);
    read(fd, buf, 2);
    printf("in the hole: %d %c\n", buf[0], buf[1]);
    close(fd);
}

static void protection(void) {
    map = mmap(NULL, 3 * PAGE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    memset(map, 0, 3 * PAGE);
    map[2 * PAGE] = 7;
    mprotect(map, PAGE, PROT_READ);
    printf("read only: %d, written: signal %d\n", map[0], -end_of(write_first));
    printf("executed: signal %d, ", -end_of(run_first));
    mprotect(map, PAGE, PROT_READ | PROT_EXEC);
    printf("with PROT_EXEC: signal %d\n", -end_of(run_first));
    mprotect(map + 2 * PAGE, PAGE, PROT_NONE);
    printf("no access: signal %d, ", -end_of(read_third));
    int fd = open("/f", O_RDWR);
    printf("by read: %s, ", why(read(fd, map + 2 * PAGE, 1) < 0));
    close(fd);
    mprotect(map + 2 * PAGE, PAGE, PROT_READ);
    printf("again: %d\n", end_of(read_third));
    printf("write and execute: %s\n", why(mprotect(map, PAGE, 7) < 0));
    munmap(map + PAGE, PAGE);
    printf("over a gap: %s, ", why(mprotect(map, 3 * PAGE, PROT_READ) < 0));
    char *again = mmap(map + PAGE, PAGE, PROT_READ | PROT_WRITE,
                       MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED, -1, 0);
    printf("filled: %d, %s\n", again == map + PAGE, why(mprotect(map, 3 * PAGE, PROT_READ) < 0));
    munmap(map, 3 * PAGE);
    void *m = mmap(NULL, 1000000000, PROT_READ, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    printf("too much: %s, ", why(m == MAP_FAILED));
    struct sysinfo was, is;
    sysinfo(&was);
    m = mmap(NULL, 5000 * PAGE, PROT_READ, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    sysinfo(&is);
    printf("more than there is: %s, which keeps %ld pages, ", why(m == MAP_FAILED),
           (long)(was.freeram - is.freeram));
    printf("munmap of half a page: %s\n", why(munmap(map + 100, PAGE) < 0));
}

static int ended(pid_t pid) {
    int st;
    waitpid(pid, &st, 0);
    return WIFSIGNALED(st) ? -WTERMSIG(st) : WEXITSTATUS(st);
}

static void on_int(int s) {
    printf("handler %d\n", s);
}

static void spawning(void) {
    extern char **environ;
    pid_t pid = -1;
    char *argv[] = {"echo", "hello", "there", NULL};
    fflush(stdout);
    int r = posix_spawnp(&pid, "echo", NULL, NULL, argv, environ);
    printf("spawned: %d, ended %d\n", r, ended(pid));

    posix_spawn_file_actions_t fa;
    posix_spawn_file_actions_init(&fa);
    posix_spawn_file_actions_addopen(&fa, 1, "/out", O_WRONLY | O_CREAT | O_TRUNC, 0644);
    posix_spawnattr_t attr;
    posix_spawnattr_init(&attr);
    posix_spawnattr_setflags(&attr, POSIX_SPAWN_SETPGROUP);
    r = posix_spawn(&pid, "/bin/echo", &fa, &attr, argv, environ);
    printf("to a file: %d, ended %d, ", r, ended(pid));
    posix_spawn_file_actions_destroy(&fa);
    char buf[20] = "";
    int fd = open("/out", O_RDONLY);
    read(fd, buf, 19);
    close(fd);
    printf("%s", buf);

    pid = 5;
    errno = 0;
    r = posix_spawnp(&pid, "nothing", NULL, NULL, argv, environ);
    printf("no such program: %s, errno %d, pid %d, ", strerror(r), errno, pid);
    printf("children: %s\n", why(wait(NULL) < 0));
    posix_spawn_file_actions_init(&fa);
    posix_spawn_file_actions_addopen(&fa, 0, "/none", O_RDONLY, 0);
    r = posix_spawnp(&pid, "echo", &fa, NULL, argv, environ);
    printf("no such file: %s\n", strerror(r));
    posix_spawn_file_actions_destroy(&fa);

    /* A script, which the shell runs: the shell is this very program. */
    fd = open("/script", O_WRONLY | O_CREAT, 0755);
    write(fd, "echo", 4);
    close(fd);
    char *script[] = {"script", "arg", NULL};
    r = posix_spawnp(&pid, "/script", NULL, NULL, script, environ);
    printf("a script: %d, ended %d\n", r, ended(pid));

    /* Nothing is promised for the memory of this process: fork fails. */
    signal(SIGINT, on_int);
    char *heap = sbrk(0);
    long n = 0;
    while (sbrk(100 * PAGE) != (void *)-1)
        n += 100;
    sbrk(-200 * PAGE);
    n -= 200;
    printf("fork: %s\n", why(fork() < 0));
    fflush(stdout);
    r = posix_spawnp(&pid, "echo", NULL, NULL, argv, environ);
    printf("spawned: %d, ended %d\n", r, ended(pid));
    brk(heap);
    raise(SIGINT);
}

int main(int argc, char **argv) {
    if (argc > 1) {               /* as the shell, for a script */
        printf("sh %s %s\n", argv[1], argc > 2 ? argv[2] : "");
        return 3;
    }
    memory();
    files();
    protection();
    spawning();
    return 0;
}
