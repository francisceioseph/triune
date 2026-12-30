/* run_each: runs every program that /t/list names, each for some seconds at most and
   from the folder of its suite, as the run.sh of os-test does, and writes what each wrote
   between lines of its own. */
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

#define SECONDS 400

static volatile sig_atomic_t late;

static void on_alarm(int s) {
    (void)s;
    late = 1;
}

static void run(const char *name) {
    char suite[200], path[200];
    size_t n = strcspn(name, "/");
    snprintf(suite, sizeof suite, "/t/%.*s", (int)n, name);
    snprintf(path, sizeof path, ".%s", name + n);
    if (chdir(suite) < 0)
        return;
    fflush(stdout);
    unlink("/tmp/.out");
    pid_t pid = fork();
    if (pid == 0) {
        int out = open("/tmp/.out", O_RDWR | O_CREAT | O_TRUNC, 0600);
        dup2(out, 1);
        dup2(out, 2);
        if (out > 2)
            close(out);
        setpgid(0, 0);
        execl(path, path, (char *)NULL);
        _exit(127);
    }
    late = 0;
    alarm(SECONDS);
    int status;
    while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {
        if (late)
            kill(-pid, SIGKILL);
    }
    alarm(0);
    kill(-pid, SIGKILL);
    while (waitpid(-1, NULL, WNOHANG) > 0)
        ;
    int code = WIFSIGNALED(status) ? 128 + WTERMSIG(status) : WEXITSTATUS(status);
    printf("\n@@@ %s\n", name);
    int in = open("/tmp/.out", O_RDONLY);
    char buf[512];
    ssize_t got;
    long all = 0;
    while (in >= 0 && (got = read(in, buf, sizeof buf)) > 0 && all < 20000) {
        fwrite(buf, 1, (size_t)got, stdout);
        all += got;
    }
    close(in);
    if (late)
        printf("too late\n");
    if (all == 0 || code >= 2)
        printf("exit: %d\n", code);
}

int main(void) {
    struct sigaction act;
    memset(&act, 0, sizeof act);
    act.sa_handler = on_alarm;
    sigaction(SIGALRM, &act, NULL);
    FILE *list = fopen("/t/list", "re");
    char name[200];
    while (list != NULL && fgets(name, sizeof name, list) != NULL) {
        name[strcspn(name, "\n")] = 0;
        run(name);
    }
    printf("\n@@@ end\n");
    return 0;
}
