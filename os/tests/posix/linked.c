/* Programs that use shared libraries (ADR-0083): those that fit their
   libraries run, and execve refuses the others. */
#include <errno.h>
#include <fcntl.h>
#include <spawn.h>
#include <stdio.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

static void run(char *path) {
    char *argv[] = {path, "hello", NULL};
    fflush(stdout);
    int pid = fork();
    if (pid == 0) {
        execv(path, argv);
        printf("%s: %s\n", path, strerror(errno));
        fflush(stdout);
        _exit(1);
    }
    int st = 0;
    waitpid(pid, &st, 0);
    /* execvp gives what is no program to sh, but not these. */
    int code = posix_spawnp(&pid, path, NULL, NULL, argv, environ);
    if (code == 0)
        waitpid(pid, &st, 0);
    printf("status %d, spawned: %s\n", WEXITSTATUS(st), code == 0 ? "ok" : strerror(code));
}

static const char constant[] = "\0\0\0\0\0\0\0\0\0\0\0";

int main(void) {
    run("/bin/good");
    run("/bin/stale");
    run("/bin/alone");
    run("/bin/program");
    run("/bin/folder");
    run("/bin/twice");
    run("/lib/libc");
    run("/bin/old");

    /* A library cannot be written while a program uses it. */
    int in[2];
    pipe(in);
    int pid = fork();
    if (pid == 0) {
        dup2(in[0], 0);
        close(in[0]);
        close(in[1]);
        char *argv[] = {"cat", NULL};
        execv("/bin/cat", argv);
        _exit(1);
    }
    write(in[1], "ready\n", 6);
    sleep(1);
    int fd = open("/lib/libc", O_WRONLY);
    printf("in use: %s\n", fd < 0 ? strerror(errno) : "opened");
    close(in[1]);
    waitpid(pid, NULL, 0);
    fd = open("/lib/libc", O_WRONLY);
    printf("after: %s\n", fd < 0 ? strerror(errno) : "opened");
    close(fd);

    /* Constants are not instructions. */
    fflush(stdout);
    pid = fork();
    if (pid == 0) {
        void (*f)(void) = (void (*)(void))(((__tword)constant + 2) / 3 * 3);
        f();
        _exit(0);
    }
    int st = 0;
    waitpid(pid, &st, 0);
    printf("constants executed: signal %d\n", WTERMSIG(st));
    return 0;
}
