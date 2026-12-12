/* init: the first process. It opens the console as standard input,
   output and error, writes /etc/motd, runs the shell with the environment
   PATH=/bin and HOME=/, and ends with the shell's status, which stops the
   machine (os/interface.md). */
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <sys/wait.h>
#include <unistd.h>

int main(void) {
    if (open("/dev/console", O_RDWR) != 0)
        return 1;
    dup(0);
    dup(0);
    int motd = open("/etc/motd", O_RDONLY);
    if (motd >= 0) {
        char buf[256];
        long n;
        while ((n = read(motd, buf, sizeof buf)) > 0)
            write(1, buf, (size_t)n);
        close(motd);
    }
    /* Ctrl-C and Ctrl-\ never end the first process (ADR-0045). */
    signal(SIGINT, SIG_IGN);
    signal(SIGQUIT, SIG_IGN);
    char *argv[2];
    argv[0] = "sh";
    argv[1] = NULL;
    char *envp[3];
    envp[0] = "PATH=/bin";
    envp[1] = "HOME=/";
    envp[2] = NULL;
    pid_t pid = fork();
    if (pid < 0) {
        perror("init: fork");
        return 1;
    }
    if (pid == 0) {
        execve("/bin/sh", argv, envp);
        perror("init: /bin/sh");
        _exit(127);
    }
    int status = 0;
    for (;;) {
        pid_t w = wait(&status);
        if (w == pid)
            break;
        if (w < 0)
            return 1;
    }
    return WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
}
