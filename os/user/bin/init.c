/* init: the first process. It opens the console as standard input,
   output and error, writes /etc/motd, and runs a shell as the user that
   /etc/autologin names, at home, or as root if it names nobody (ADR-0086).
   It ends with the shell's status, which stops the machine
   (os/interface.md). */
#include <fcntl.h>
#include <pwd.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/wait.h>
#include <unistd.h>

/* "NAME=" and the longest field of a line of /etc/passwd. */
static char home[600], user[600], logname[600];

/* The user of the session, or NULL for root without a home of its own. */
static struct passwd *session(void) {
    char name[256];
    int fd = open("/etc/autologin", O_RDONLY);
    if (fd < 0)
        return NULL;
    long n = read(fd, name, sizeof name - 1);
    close(fd);
    if (n <= 0)
        return NULL;
    name[n] = 0;
    char *end = strchr(name, '\n');
    if (end != NULL)
        *end = 0;
    struct passwd *p = getpwnam(name);
    if (p == NULL)
        fprintf(stderr, "init: /etc/autologin: %s: no such user\n", name);
    return p;
}

int main(void) {
    if (open("/dev/console", O_RDWR | O_NOCTTY) != 0)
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
    struct passwd *p = session();
    char *argv[2];
    argv[0] = "sh";
    argv[1] = NULL;
    char *envp[5];
    envp[0] = "PATH=/bin";
    envp[1] = "HOME=/";
    envp[2] = NULL;
    char *shell = "/bin/sh";
    if (p != NULL) {
        sprintf(home, "HOME=%s", p->pw_dir);
        sprintf(user, "USER=%s", p->pw_name);
        sprintf(logname, "LOGNAME=%s", p->pw_name);
        envp[1] = home;
        envp[2] = user;
        envp[3] = logname;
        envp[4] = NULL;
        if (p->pw_shell[0] != 0)
            shell = p->pw_shell;
    }
    pid_t pid = fork();
    if (pid < 0) {
        perror("init: fork");
        return 1;
    }
    if (pid == 0) {
        /* A session of its own, whose terminal is the console. */
        setsid();
        ioctl(0, TIOCSCTTY, NULL);
        signal(SIGINT, SIG_DFL);
        signal(SIGQUIT, SIG_DFL);
        if (p != NULL && (setgid(p->pw_gid) < 0 || setuid(p->pw_uid) < 0)) {
            perror("init: setuid");
            _exit(126);
        }
        if (p != NULL && chdir(p->pw_dir) < 0)
            perror(p->pw_dir);
        execve(shell, argv, envp);
        fprintf(stderr, "init: ");
        perror(shell);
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
