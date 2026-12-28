/* login: asks who is there, and starts the session of that user:

       login [-a] [USER]

   It asks for the name, unless USER is given, and for the password, if there is
   one. With -a it asks nothing the first time, if /etc/autologin names a user
   (ADR-0086). Then it writes /etc/motd and becomes the user's shell, in the
   user's home. init runs it on each terminal (ADR-0093). The console, the screen and
   the pointer are taken from whoever was there before, and given to the user
   (ADR-0125). */
#include <crypt.h>
#include <fcntl.h>
#include <grp.h>
#include <pwd.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <termios.h>
#include <unistd.h>

#define LINE 256

/* Room for "NAME=value". */
static char home[LINE + 10], user[LINE + 10], logname[LINE + 10];

/* Takes the first line of fd, at most LINE - 1 octets of it; 0 at the end. */
static int read_line(int fd, char *line) {
    int n = 0;
    char c = 0;
    while (read(fd, &c, 1) == 1 && c != '\n') {
        if (n < LINE - 1)
            line[n++] = c;
    }
    line[n] = 0;
    return n > 0 || c == '\n';
}

static void show_motd(void) {
    char buf[256];
    long n;
    int fd = open("/etc/motd", O_RDONLY);
    if (fd < 0)
        return;
    while ((n = read(fd, buf, sizeof buf)) > 0)
        write(1, buf, (size_t)n);
    close(fd);
}

/* The session before may have left the terminal without lines or echo. */
static void make_sane(void) {
    struct termios t;
    if (tcgetattr(0, &t) < 0)
        return;
    t.c_iflag |= ICRNL;
    t.c_oflag |= OPOST | ONLCR;
    t.c_lflag |= ICANON | ECHO | ECHOE | ECHOK | ISIG;
    tcsetattr(0, TCSANOW, &t);
}

/* Gives the console, the screen and the pointer to a user alone. */
static void give(uid_t uid) {
    static const char *const paths[3] = { "/dev/console", "/dev/screen", "/dev/pointer" };
    struct stat st;
    for (int i = 0; i < 3; i++) {
        if (stat(paths[i], &st) == 0 && st.st_uid != uid)
            chown(paths[i], uid, (gid_t)-1);
        if (stat(paths[i], &st) == 0 && (st.st_mode & 0777) != 0600)
            chmod(paths[i], 0600);
    }
}

/* The user of the session, or NULL if the input ended. */
static struct passwd *ask(char *name) {
    for (;;) {
        while (name[0] == 0) {
            printf("login: ");
            fflush(stdout);
            if (!read_line(0, name))
                return NULL;
        }
        struct passwd *p = getpwnam_shadow(name);
        if (p != NULL && p->pw_passwd[0] == 0)
            return p;
        /* The same is asked when there is no such user, who then learns that
           something was wrong, and not what. */
        char *typed = getpass("Password: ");
        if (typed == NULL)
            return NULL;
        int good = crypt_checkpass(typed, p != NULL ? p->pw_passwd : "*") == 0;
        memset(typed, 0, strlen(typed));
        if (good)
            return p;
        sleep(1);
        printf("Login incorrect\n");
        name[0] = 0;
    }
}

int main(int argc, char **argv) {
    static char name[LINE];
    int automatic = argc > 1 && strcmp(argv[1], "-a") == 0;
    if (argc - automatic > 2 || (argc > 1 && !automatic && argv[1][0] == '-')) {
        fprintf(stderr, "usage: login [-a] [USER]\n");
        return 2;
    }
    if (geteuid() != 0) {
        fprintf(stderr, "login: only root can start a session; su USER is for others\n");
        return 1;
    }
    const char *tty = ttyname(0);
    int console = tty != NULL && strcmp(tty, "/dev/console") == 0;
    if (console)
        vhangup();
    make_sane();
    /* The keyboard cannot end who asks. */
    signal(SIGINT, SIG_IGN);
    signal(SIGQUIT, SIG_IGN);
    signal(SIGTSTP, SIG_IGN);
    struct passwd *p = NULL;
    if (automatic) {
        int fd = open("/etc/autologin", O_RDONLY);
        if (fd >= 0) {
            read_line(fd, name);
            close(fd);
            p = getpwnam(name);
            if (p == NULL && name[0] != 0)
                fprintf(stderr, "login: /etc/autologin: %s: no such user\n", name);
            name[0] = 0;
        }
    }
    if (p == NULL) {
        if (argc - automatic == 2)
            snprintf(name, sizeof name, "%s", argv[1 + automatic]);
        p = ask(name);
        if (p == NULL)
            return 1;
    }
    show_motd();
    if (console)
        give(p->pw_uid);
    snprintf(home, sizeof home, "HOME=%s", p->pw_dir);
    snprintf(user, sizeof user, "USER=%s", p->pw_name);
    snprintf(logname, sizeof logname, "LOGNAME=%s", p->pw_name);
    char *envp[5];
    envp[0] = "PATH=/bin";
    envp[1] = home;
    envp[2] = user;
    envp[3] = logname;
    envp[4] = NULL;
    /* The groups first: after setuid they could not change. */
    if (initgroups(p->pw_name, p->pw_gid) < 0 || setgid(p->pw_gid) < 0 || setuid(p->pw_uid) < 0) {
        perror("login");
        return 126;
    }
    /* What the user opens, the next vhangup takes away: not so what root opened. */
    int own = console ? open("/dev/console", O_RDWR) : -1;
    for (int i = 0; own >= 0 && i < 3; i++)
        dup2(own, i);
    if (own > 2)
        close(own);
    if (chdir(p->pw_dir) < 0)
        perror(p->pw_dir);
    char *shell = p->pw_shell[0] != 0 ? p->pw_shell : "/bin/sh";
    char *args[2];
    args[0] = "sh";
    args[1] = NULL;
    signal(SIGINT, SIG_DFL);
    signal(SIGQUIT, SIG_DFL);
    signal(SIGTSTP, SIG_DFL);
    execve(shell, args, envp);
    fprintf(stderr, "login: ");
    perror(shell);
    return 127;
}
