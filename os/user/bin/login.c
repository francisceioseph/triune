/* login: asks who is there, and starts the session of that user:

       login [-a] [-w] [USER]

   It asks for the name, unless USER is given, and for the password, if there is
   one. With -a it asks nothing the first time, if /etc/autologin names a user
   (ADR-0086). With -w it asks in a window, which the program welcome shows as the
   user "welcome", who may do nothing else, and the session is the workspace
   (ADR-0125). Then it writes /etc/motd and becomes the user's shell, in the
   user's home. init runs it on each terminal (ADR-0093). The console, the screen and
   the pointer are taken from whoever was there before, and given to the user
   (ADR-0125). */
#include <crypt.h>
#include <errno.h>
#include <fcntl.h>
#include <grp.h>
#include <pwd.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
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

/* Whether nobody has chosen the password of root yet, which the first su does. The
   entry of a user that was looked up before is not there any more after this. */
static int is_root_open(void) {
    struct passwd *p = getpwnam_shadow("root");
    return p != NULL && strcmp(p->pw_passwd, "!") == 0;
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

/* The user of that name, if the password is right or there is none; else NULL, after
   a while. */
static struct passwd *check(const char *name, const char *typed) {
    struct passwd *p = getpwnam_shadow(name);
    if (p != NULL && p->pw_passwd[0] == 0)
        return p;
    if (crypt_checkpass(typed, p != NULL ? p->pw_passwd : "*") == 0)
        return p;
    sleep(1);
    return NULL;
}

/* Has the console as the user that this process is now: what a user opens, the next
   vhangup takes away, and not so what root opened. */
static void open_console(void) {
    int fd = open("/dev/console", O_RDWR);
    for (int i = 0; fd >= 0 && i < 3; i++)
        dup2(fd, i);
    if (fd > 2)
        close(fd);
}

/* In the child: the program that shows the window, with the pipes as 3 and 4. */
static void show_window(struct passwd *w, int from, int to) {
    char *args[3];
    char *envp[3];
    int in = fcntl(from, F_DUPFD, 10);
    int out = fcntl(to, F_DUPFD, 10);
    if (in < 0 || out < 0 || dup2(in, 3) < 0 || dup2(out, 4) < 0)
        _exit(126);
    for (int fd = 5; fd < 32; fd++)
        close(fd);
    /* A session of its own, so that /dev/tty is nothing to whatever it leaves behind. */
    setsid();
    if (setgroups(0, NULL) < 0 || setgid(w->pw_gid) < 0 || setuid(w->pw_uid) < 0)
        _exit(126);
    open_console();
    args[0] = "windows";
    args[1] = "/bin/welcome";
    args[2] = NULL;
    envp[0] = "PATH=/bin";
    envp[1] = "HOME=/";
    envp[2] = NULL;
    execve("/bin/windows", args, envp);
    _exit(127);
}

/* Asks in a window, and again if the program that shows it ends well before anybody
   is in. NULL if there can be none. */
static struct passwd *ask_in_window(void) {
    static char name[LINE], typed[LINE];
    struct passwd *w = getpwnam("welcome");
    if (w == NULL)
        return NULL;
    uid_t uid = w->pw_uid;
    for (;;) {
        int up[2], down[2];
        if (pipe(up) < 0 || pipe(down) < 0) {
            perror("login");
            return NULL;
        }
        w = getpwnam("welcome");
        give(uid);
        pid_t child = fork();
        if (child == 0)
            show_window(w, down[0], up[1]);
        close(down[0]);
        close(up[1]);
        struct passwd *p = NULL;
        int status = 1;
        /* A line says what is wanted; the name and the password follow it. */
        while (child > 0 && p == NULL && read_line(up[0], name)) {
            if (strcmp(name, "halt") == 0) {
                kill(1, SIGTERM);
                continue;
            }
            if (strcmp(name, "in") != 0 || !read_line(up[0], name) || !read_line(up[0], typed))
                break;
            p = check(name, typed);
            memset(typed, 0, sizeof typed);
            if (p == NULL)
                write(down[1], "no\n", 3);
        }
        close(down[1]);
        close(up[0]);
        while (child > 0 && waitpid(child, &status, 0) < 0 && errno == EINTR) {
        }
        vhangup();
        make_sane();
        if (p != NULL || status != 0)
            return p;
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
        p = check(name, typed);
        memset(typed, 0, strlen(typed));
        if (p != NULL)
            return p;
        printf("Login incorrect\n");
        name[0] = 0;
    }
}

int main(int argc, char **argv) {
    static char name[LINE];
    int automatic = 0, window = 0, bad = 0, c;
    while ((c = getopt(argc, argv, "aw")) != -1) {
        automatic |= c == 'a';
        window |= c == 'w';
        bad |= c == '?';
    }
    if (bad || argc - optind > 1) {
        fprintf(stderr, "usage: login [-a] [-w] [USER]\n");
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
    /* Before the user of the session is looked up: both are in the same place. */
    int root_open = is_root_open();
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
    window = window && console;
    if (p == NULL && window) {
        p = ask_in_window();
        if (p == NULL)
            fprintf(stderr, "login: there can be no window\n");
    }
    if (p == NULL) {
        window = 0;
        if (optind < argc)
            snprintf(name, sizeof name, "%s", argv[optind]);
        p = ask(name);
        if (p == NULL)
            return 1;
    }
    if (!window) {
        show_motd();
        if (root_open)
            printf("root has no password yet. Run su to choose one, before another program does.\n");
        fflush(stdout);
    }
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
    if (console)
        open_console();
    if (chdir(p->pw_dir) < 0)
        perror(p->pw_dir);
    char *shell = p->pw_shell[0] != 0 ? p->pw_shell : "/bin/sh";
    char *args[4];
    args[0] = "sh";
    args[1] = window ? "-c" : NULL;
    args[2] = "workspace";
    args[3] = NULL;
    signal(SIGINT, SIG_DFL);
    signal(SIGQUIT, SIG_DFL);
    signal(SIGTSTP, SIG_DFL);
    execve(shell, args, envp);
    fprintf(stderr, "login: ");
    perror(shell);
    return 127;
}
