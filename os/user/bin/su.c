/* su: runs a shell as another user, root if none is named, or with -c one
   command. Its file has the set-user-ID bit. A user whose second field in
   /etc/passwd is not empty can only be reached by root, since there are no
   passwords (ADR-0086). */
#include <grp.h>
#include <pwd.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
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

int main(int argc, char **argv) {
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
    struct passwd *p = getpwnam(name);
    if (p == NULL) {
        fprintf(stderr, "su: %s: no such user\n", name);
        return 1;
    }
    if (getuid() != 0 && p->pw_passwd[0] != 0) {
        fprintf(stderr, "su: %s: not without a password, and there are none\n", name);
        return 1;
    }
    /* The group first: after setuid it could not change. */
    if (setgid(p->pw_gid) < 0 || setuid(p->pw_uid) < 0) {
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
