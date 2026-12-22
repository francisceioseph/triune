/* init: the first process. It runs what /etc/inittab says, a line for each
   (ADR-0093):

       TERMINAL::ACTION:PROGRAM [ARGUMENT...]

   The actions are sysinit, which init waits for before it goes on; once;
   respawn, which starts again whenever it ends; and last, whose end stops the
   machine with its status. A program with a terminal, such as console, has a
   session on it; one without reads nothing and writes to the console. Lines
   that begin with # say nothing. Without the file, the shell is the last
   program on the console.

   SIGTERM to process 1, which halt sends, stops the machine: every process gets
   SIGTERM and, two seconds later, SIGKILL. */
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define ENTRIES 16
#define WORDS 16
/* A program that ends sooner than this waits before it starts again. */
#define SOON 1
#define PAUSE 5

enum { SYSINIT, ONCE, RESPAWN, LAST };

struct entry {
    char terminal[32];
    int action;
    char *argv[WORDS + 1];
    pid_t pid;                    /* or 0 when it does not run */
    time_t began;
    time_t due;                   /* when it may start; -1 for never again */
};

static char text[4096];
static struct entry entries[ENTRIES];
static int count;
static volatile sig_atomic_t stopping;

static void on_term(int s) {
    (void)s;
    stopping = 1;
}

/* Only ends a wait. */
static void on_signal(int s) {
    (void)s;
}

static time_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec;
}

/* Takes the line s, whose number is n. */
static void parse(char *s, int n) {
    static const char *const actions[] = {"sysinit", "once", "respawn", "last"};
    char *field[3];
    for (int i = 0; i < 3; i++) {
        field[i] = s;
        s = strchr(s, ':');
        if (s == NULL) {
            fprintf(stderr, "init: /etc/inittab:%d: a line has four fields\n", n);
            return;
        }
        *s++ = 0;
    }
    struct entry *e = &entries[count];
    memset(e, 0, sizeof *e);
    e->action = -1;
    for (int i = 0; i < 4; i++) {
        if (strcmp(field[2], actions[i]) == 0)
            e->action = i;
    }
    int words = 0;
    while (words < WORDS) {
        while (*s == ' ' || *s == '\t')
            s++;
        if (*s == 0)
            break;
        e->argv[words++] = s;
        while (*s != 0 && *s != ' ' && *s != '\t')
            s++;
        if (*s != 0)
            *s++ = 0;
    }
    if (e->action < 0 || words == 0 || *s != 0 || strlen(field[0]) >= sizeof e->terminal || count == ENTRIES - 1) {
        fprintf(stderr, "init: /etc/inittab:%d: a wrong line\n", n);
        return;
    }
    strcpy(e->terminal, field[0]);
    count++;
}

static void read_table(void) {
    int fd = open("/etc/inittab", O_RDONLY);
    if (fd >= 0) {
        int n = 0;
        long got;
        while (n < (int)sizeof text - 1 && (got = read(fd, text + n, sizeof text - 1 - (size_t)n)) > 0)
            n += (int)got;
        close(fd);
        text[n] = 0;
        int line = 1;
        for (char *s = text; *s != 0; line++) {
            char *end = strchr(s, '\n');
            if (end != NULL)
                *end = 0;
            if (*s != 0 && *s != '#')
                parse(s, line);
            if (end == NULL)
                break;
            s = end + 1;
        }
    }
    for (int i = 0; i < count; i++) {
        if (entries[i].action == RESPAWN || entries[i].action == LAST)
            return;
    }
    /* Nobody could use the machine. */
    struct entry *e = &entries[count++];
    memset(e, 0, sizeof *e);
    strcpy(e->terminal, "console");
    e->action = LAST;
    e->argv[0] = "/bin/sh";
}

/* In the child: its files, its session and its program. */
static void run(struct entry *e) {
    setsid();
    if (e->terminal[0] != 0) {
        char path[48];
        sprintf(path, "/dev/%s", e->terminal);
        int fd = open(path, O_RDWR | O_NOCTTY);
        if (fd < 0) {
            fprintf(stderr, "init: ");
            perror(path);
            _exit(126);
        }
        ioctl(fd, TIOCSCTTY, NULL);
        for (int i = 0; i < 3; i++)
            dup2(fd, i);
        if (fd > 2)
            close(fd);
    } else {
        int fd = open("/dev/null", O_RDONLY);
        if (fd > 0) {
            dup2(fd, 0);
            close(fd);
        }
    }
    signal(SIGINT, SIG_DFL);
    signal(SIGQUIT, SIG_DFL);
    sigset_t none;
    sigemptyset(&none);
    sigprocmask(SIG_SETMASK, &none, NULL);
    char *path = e->argv[0];
    /* A program is called by its name, and not by its path. */
    char *name = strrchr(path, '/');
    e->argv[0] = name != NULL ? name + 1 : path;
    char *envp[3];
    envp[0] = "PATH=/bin";
    envp[1] = "HOME=/";
    envp[2] = NULL;
    execve(path, e->argv, envp);
    fprintf(stderr, "init: ");
    perror(path);
    _exit(127);
}

static void start(struct entry *e) {
    e->began = now();
    e->pid = fork();
    if (e->pid == 0)
        run(e);
    if (e->pid < 0) {
        perror("init: fork");
        e->pid = 0;
        e->due = e->began + PAUSE;
    }
}

/* Everybody ends, and then the machine. */
static int stop(int status) {
    signal(SIGTERM, SIG_IGN);
    if (kill(-1, SIGTERM) == 0) {
        /* One that is stopped has to go on to hear of it. */
        kill(-1, SIGCONT);
        for (int i = 0; i < 40; i++) {
            pid_t w;
            while ((w = waitpid(-1, NULL, WNOHANG)) > 0) {
            }
            if (w < 0)
                return status;
            struct timespec t;
            t.tv_sec = 0;
            t.tv_nsec = 50000000;
            nanosleep(&t, NULL);
        }
        kill(-1, SIGKILL);
        while (wait(NULL) > 0) {
        }
    }
    return status;
}

int main(void) {
    if (open("/dev/console", O_RDWR | O_NOCTTY) != 0)
        return 1;
    dup(0);
    dup(0);
    /* Ctrl-C and Ctrl-\ never end the first process (ADR-0045). */
    signal(SIGINT, SIG_IGN);
    signal(SIGQUIT, SIG_IGN);
    signal(SIGTERM, on_term);
    signal(SIGCHLD, on_signal);
    signal(SIGALRM, on_signal);
    read_table();
    /* Signals come only in sigsuspend, so that none is missed between a look
       and the wait. */
    sigset_t all, none;
    sigfillset(&all);
    sigemptyset(&none);
    sigprocmask(SIG_SETMASK, &all, NULL);
    for (;;) {
        if (stopping)
            return stop(0);
        /* The processes of others come here when their parents end. */
        int status;
        pid_t w;
        while ((w = waitpid(-1, &status, WNOHANG)) > 0) {
            for (int i = 0; i < count; i++) {
                struct entry *e = &entries[i];
                if (e->pid != w)
                    continue;
                e->pid = 0;
                if (e->action == LAST)
                    return stop(WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status));
                if (e->action != RESPAWN)
                    e->due = -1;
                else
                    e->due = now() - e->began <= SOON ? now() + PAUSE : 0;
            }
        }
        time_t next = 0;
        int waits = 0;            /* a sysinit runs: the rest comes after it */
        for (int i = 0; i < count && !waits; i++) {
            struct entry *e = &entries[i];
            if (e->pid == 0 && e->due >= 0) {
                if (e->due <= now())
                    start(e);
                if (e->pid == 0 && (next == 0 || e->due < next))
                    next = e->due;
            }
            waits = e->action == SYSINIT && e->pid != 0;
        }
        if (next != 0)
            alarm(next > now() ? (unsigned int)(next - now()) : 1);
        sigsuspend(&none);
    }
}
