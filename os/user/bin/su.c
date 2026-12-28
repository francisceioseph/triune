/* su: runs a shell as another user, root if none is named, or with -c one
   command:

       su [USER] [-c COMMAND]

   It asks for the user's password, if there is one and it is not root who runs
   su. If root has none yet, which is ! in /etc/shadow, whoever asks first chooses
   it (ADR-0125). Its file has the set-user-ID bit (ADR-0086, ADR-0093). */
#include <crypt.h>
#include <fcntl.h>
#include <grp.h>
#include <pwd.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

/* Room for "NAME=value". */
static char home[300], user[300], logname[300];

static char *variable(char *to, size_t size, const char *name, const char *value) {
    if (snprintf(to, size, "%s=%s", name, value) >= (int)size) {
        fprintf(stderr, "su: %s is too long\n", name);
        exit(1);
    }
    return to;
}

/* Has passwd ask for the first password of root: 0 if it got one. */
static int choose(void) {
    char *args[3];
    char *envp[1];
    int status = 1;
    args[0] = "passwd";
    args[1] = "root";
    args[2] = NULL;
    envp[0] = NULL;
    fprintf(stderr, "root has no password yet. Who chooses it now owns this machine.\n");
    pid_t child = fork();
    if (child == 0) {
        execve("/bin/passwd", args, envp);
        _exit(127);
    }
    if (child < 0 || waitpid(child, &status, 0) < 0 || status != 0)
        return -1;
    return 0;
}

int main(int argc, char **argv) {
    /* Whoever runs this may have closed the first descriptors: no file of ours
       may take the place of the standard error. */
    int fd;
    while ((fd = open("/dev/null", O_RDWR)) >= 0 && fd <= 2) {
    }
    close(fd);
    int i = 1;
    const char *name = "root";
    if (i < argc && argv[i][0] != '-')
        name = argv[i++];
    char *command = NULL;
    if (i + 1 < argc && strcmp(argv[i], "-c") == 0) {
        command = argv[i + 1];
        i += 2;
    }
    if (i != argc) {
        fprintf(stderr, "usage: su [USER] [-c COMMAND]\n");
        return 2;
    }
    struct passwd *p = getpwnam_shadow(name);
    if (p == NULL) {
        fprintf(stderr, "su: %s: no such user\n", name);
        return 1;
    }
    if (getuid() != 0 && p->pw_uid == 0 && strcmp(p->pw_passwd, "!") == 0) {
        if (choose() < 0)
            return 1;
    } else if (getuid() != 0 && p->pw_passwd[0] != 0) {
        char *typed = getpass("Password: ");
        int good = typed != NULL && crypt_checkpass(typed, p->pw_passwd) == 0;
        if (typed != NULL)
            memset(typed, 0, strlen(typed));
        if (!good) {
            sleep(1);
            fprintf(stderr, "su: that is not the password\n");
            return 1;
        }
    }
    /* The groups first: after setuid they could not change. */
    if (initgroups(p->pw_name, p->pw_gid) < 0 || setgid(p->pw_gid) < 0 || setuid(p->pw_uid) < 0) {
        perror("su");
        return 1;
    }
    /* Nothing of the caller's environment reaches the shell but TERM. */
    static char term[300];
    char *envp[6];
    int n = 0;
    envp[n++] = "PATH=/bin";
    envp[n++] = variable(home, sizeof home, "HOME", p->pw_dir);
    envp[n++] = variable(user, sizeof user, "USER", p->pw_name);
    envp[n++] = variable(logname, sizeof logname, "LOGNAME", p->pw_name);
    if (getenv("TERM") != NULL)
        envp[n++] = variable(term, sizeof term, "TERM", getenv("TERM"));
    envp[n] = NULL;
    char *shell = p->pw_shell[0] != 0 ? p->pw_shell : "/bin/sh";
    char *args[4];
    args[0] = "sh";
    args[1] = command != NULL ? "-c" : NULL;
    args[2] = command;
    args[3] = NULL;
    execve(shell, args, envp);
    perror(shell);
    return 127;
}
