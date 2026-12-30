/* spawn.c: posix_spawn (ADR-0082). The new process borrows the memory of this
   one, which waits, so nothing is copied and no memory is promised twice. It
   runs on a stack of its own, changes nothing but what is said here, and
   runs the program. The functions return an error number, and leave errno. */
#include <errno.h>
#include <fcntl.h>
#include <spawn.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

#define STACK 2880                /* a multiple of 24 */

typedef __tword word;
word __borrow(word stack, void (*f)(void *), void *x);
int __exec_search(const char *file, char *const argv[], char *const envp[], char **args);
char **__script_args(char *const argv[]);
extern unsigned int __handled;

#define OPEN 0
#define CLOSE 1
#define DUP2 2
#define TCSETPGRP 3
#define CHDIR 4
#define FCHDIR 5

struct __spawn_action {
    int kind, fd, to, flags;
    char *path;
};

struct job {
    const char *path;
    const posix_spawn_file_actions_t *fa;
    const posix_spawnattr_t *attr;
    char *const *argv;
    char *const *envp;
    char **args;                  /* for posix_spawnp, or NULL */
    sigset_t mask;
    int err;
};

/* Makes descriptor from the descriptor to, and closes from. */
static int move(int from, int to) {
    if (from == to)
        return 0;
    if (dup2(from, to) < 0)
        return -1;
    return close(from);
}

static int act(const struct __spawn_action *a) {
    if (a->kind == CLOSE) {
        close(a->fd);             /* one that is not open is no error */
        return 0;
    }
    if (a->kind == TCSETPGRP)
        return tcsetpgrp(a->fd, getpgrp());
    if (a->kind == CHDIR)
        return chdir(a->path);
    if (a->kind == FCHDIR)
        return fchdir(a->fd);
    /* One that stays where it is stays open in the program too. */
    if (a->kind == DUP2)
        return a->fd == a->to ? fcntl(a->fd, F_SETFD, 0) : dup2(a->fd, a->to);
    int fd = open(a->path, a->flags, 0666);
    return fd < 0 ? -1 : move(fd, a->fd);
}

/* The new process. No signal acts on it until the handlers of the parent,
   which would run in the parent's memory, are gone. */
static void child(void *x) {
    struct job *j = x;
    const posix_spawnattr_t *a = j->attr;
    short flags = a != NULL ? a->flags : (short)0;
    int bad = 0;
    unsigned int named = flags & POSIX_SPAWN_SETSIGDEF ? (unsigned int)a->sigdefault : 0;
    unsigned int reset = __handled | named;
    for (int s = 1; s < NSIG; s++) {
        if (((reset >> (s - 1)) & 1) == 0)
            continue;
        struct sigaction old;
        sigaction(s, NULL, &old);
        /* One that is ignored stays so, unless the caller names it. */
        if (old.sa_handler != SIG_IGN || ((named >> (s - 1)) & 1) != 0)
            signal(s, SIG_DFL);
    }
    if (flags & POSIX_SPAWN_SETSID)
        bad = setsid() < 0;
    if (!bad && (flags & POSIX_SPAWN_RESETIDS))
        bad = setegid(getgid()) < 0 || seteuid(getuid()) < 0;
    if (!bad && (flags & POSIX_SPAWN_SETPGROUP))
        bad = setpgid(0, a->pgroup) < 0;
    for (int i = 0; !bad && j->fa != NULL && i < j->fa->count; i++)
        bad = act(&j->fa->actions[i]) < 0;
    if (!bad) {
        sigprocmask(SIG_SETMASK, flags & POSIX_SPAWN_SETSIGMASK ? &a->sigmask : &j->mask, NULL);
        if (j->args != NULL)
            __exec_search(j->path, j->argv, j->envp, j->args);
        else
            execve(j->path, j->argv, j->envp);
    }
    j->err = errno;
    _exit(127);
}

static int start(pid_t *pid, struct job *j) {
    int before = errno;
    __tword stack[STACK / 3];
    sigset_t all;
    sigfillset(&all);
    sigprocmask(SIG_SETMASK, &all, &j->mask);
    j->err = 0;
    word top = ((word)stack + STACK) / 24 * 24;
    word r = __borrow(top, child, j);
    if (r < 0)
        j->err = (int)-r;
    else if (j->err != 0)
        waitpid((pid_t)r, NULL, 0);
    else if (pid != NULL)
        *pid = (pid_t)r;
    sigprocmask(SIG_SETMASK, &j->mask, NULL);
    errno = before;
    return j->err;
}

int posix_spawn(pid_t *pid, const char *path, const posix_spawn_file_actions_t *fa,
                const posix_spawnattr_t *attr, char *const argv[], char *const envp[]) {
    struct job j;
    j.path = path;
    j.fa = fa;
    j.attr = attr;
    j.argv = argv;
    j.envp = envp;
    j.args = NULL;
    return start(pid, &j);
}

int posix_spawnp(pid_t *pid, const char *file, const posix_spawn_file_actions_t *fa,
                 const posix_spawnattr_t *attr, char *const argv[], char *const envp[]) {
    struct job j;
    j.path = file;
    j.fa = fa;
    j.attr = attr;
    j.argv = argv;
    j.envp = envp;
    j.args = __script_args(argv);
    if (j.args == NULL)
        return ENOMEM;
    int err = start(pid, &j);
    free(j.args);
    return err;
}

int posix_spawn_file_actions_init(posix_spawn_file_actions_t *fa) {
    fa->count = 0;
    fa->room = 0;
    fa->actions = NULL;
    return 0;
}

int posix_spawn_file_actions_destroy(posix_spawn_file_actions_t *fa) {
    for (int i = 0; i < fa->count; i++)
        free(fa->actions[i].path);
    free(fa->actions);
    return posix_spawn_file_actions_init(fa);
}

static int add(posix_spawn_file_actions_t *fa, int kind, int fd, int to, const char *path,
               int flags) {
    if (fd < 0 || to < 0)
        return EBADF;
    if (fa->count == fa->room) {
        int room = fa->room * 2 + 4;
        struct __spawn_action *more =
            realloc(fa->actions, (size_t)room * sizeof(struct __spawn_action));
        if (more == NULL)
            return ENOMEM;
        fa->actions = more;
        fa->room = room;
    }
    struct __spawn_action *a = &fa->actions[fa->count];
    a->kind = kind;
    a->fd = fd;
    a->to = to;
    a->flags = flags;
    a->path = NULL;
    if (path != NULL) {
        a->path = strdup(path);
        if (a->path == NULL)
            return ENOMEM;
    }
    fa->count++;
    return 0;
}

int posix_spawn_file_actions_addopen(posix_spawn_file_actions_t *fa, int fd, const char *path,
                                     int flags, mode_t mode) {
    (void)mode;
    return add(fa, OPEN, fd, 0, path, flags);
}

int posix_spawn_file_actions_addclose(posix_spawn_file_actions_t *fa, int fd) {
    return add(fa, CLOSE, fd, 0, NULL, 0);
}

int posix_spawn_file_actions_adddup2(posix_spawn_file_actions_t *fa, int fd, int to) {
    return add(fa, DUP2, fd, to, NULL, 0);
}

int posix_spawn_file_actions_addchdir(posix_spawn_file_actions_t *fa, const char *path) {
    return add(fa, CHDIR, 0, 0, path, 0);
}

int posix_spawn_file_actions_addfchdir(posix_spawn_file_actions_t *fa, int fd) {
    return add(fa, FCHDIR, fd, 0, NULL, 0);
}

int posix_spawn_file_actions_addtcsetpgrp_np(posix_spawn_file_actions_t *fa, int fd) {
    return add(fa, TCSETPGRP, fd, 0, NULL, 0);
}

int posix_spawnattr_init(posix_spawnattr_t *a) {
    a->flags = 0;
    a->pgroup = 0;
    a->sigdefault = 0;
    a->sigmask = 0;
    return 0;
}

int posix_spawnattr_destroy(posix_spawnattr_t *a) {
    (void)a;
    return 0;
}

int posix_spawnattr_setflags(posix_spawnattr_t *a, short flags) {
    int known = POSIX_SPAWN_RESETIDS | POSIX_SPAWN_SETSCHEDPARAM | POSIX_SPAWN_SETSCHEDULER
        | POSIX_SPAWN_SETSID | POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK;
    if (flags & ~known)
        return EINVAL;
    a->flags = flags;
    return 0;
}

int posix_spawnattr_getflags(const posix_spawnattr_t *a, short *flags) {
    *flags = a->flags;
    return 0;
}

int posix_spawnattr_setpgroup(posix_spawnattr_t *a, pid_t pgroup) {
    a->pgroup = pgroup;
    return 0;
}

int posix_spawnattr_getpgroup(const posix_spawnattr_t *a, pid_t *pgroup) {
    *pgroup = a->pgroup;
    return 0;
}

int posix_spawnattr_setsigdefault(posix_spawnattr_t *a, const sigset_t *set) {
    a->sigdefault = *set;
    return 0;
}

int posix_spawnattr_getsigdefault(const posix_spawnattr_t *a, sigset_t *set) {
    *set = a->sigdefault;
    return 0;
}

int posix_spawnattr_setsigmask(posix_spawnattr_t *a, const sigset_t *set) {
    a->sigmask = *set;
    return 0;
}

int posix_spawnattr_getsigmask(const posix_spawnattr_t *a, sigset_t *set) {
    *set = a->sigmask;
    return 0;
}
