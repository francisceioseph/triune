/* signal.c: signals and process groups (ADR-0045), and sessions (ADR-0088). */
#include <errno.h>
#include <setjmp.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>
#include "thread.h"

word __syscall(word n, word a, word b, word c, word d, word e);
void __restore_rt(void);

static int ret(word r) {
    if (r < 0) {
        errno = (int)-r;
        return -1;
    }
    return (int)r;
}

int killpg(pid_t pgid, int sig) {
    if (pgid <= 1) {
        errno = EINVAL;
        return -1;
    }
    return kill(-pgid, sig);
}

int raise(int sig) {
    /* With several threads, the one that calls gets it. */
    int e = __threaded ? pthread_kill(pthread_self(), sig) : 0;
    if (e != 0)
        errno = e;
    return e != 0 ? -1 : __threaded ? 0 : kill(getpid(), sig);
}

/* The signals that got a handler, some time: signal s is bit s − 1. */
unsigned int __handled;

/* A handler runs with ra at __restore_rt (sys.s), which calls
   rt_sigreturn when it returns. */
int sigaction(int sig, const struct sigaction *act, struct sigaction *old) {
    struct sigaction k;
    const struct sigaction *give = act;
    if (act != NULL && act->sa_handler != SIG_DFL && act->sa_handler != SIG_IGN) {
        k = *act;
        k.sa_flags = k.sa_flags | SA_RESTORER;
        k.sa_restorer = __restore_rt;
        give = &k;
        if (sig > 0 && sig < NSIG)
            __handled = __handled | (1U << (sig - 1));
    }
    return ret(__syscall(134, sig, (word)give, (word)old, 8, 0));
}

/* The signals that siginterrupt lets stop a call for good. */
static unsigned int interrupting;

/* As in BSD and glibc, a call that the handler interrupts starts again. */
sighandler_t signal(int sig, sighandler_t handler) {
    struct sigaction act, old;
    act.sa_handler = handler;
    act.sa_flags = sig > 0 && sig < NSIG && ((interrupting >> (sig - 1)) & 1) != 0 ? 0 : SA_RESTART;
    act.sa_restorer = NULL;
    act.sa_mask = 0;
    if (sigaction(sig, &act, &old) < 0)
        return SIG_ERR;
    return old.sa_handler;
}

int sigprocmask(int how, const sigset_t *set, sigset_t *old) {
    return ret(__syscall(135, how, (word)set, (word)old, 8, 0));
}

int sigsuspend(const sigset_t *set) {
    return ret(__syscall(133, (word)set, 8, 0, 0, 0));
}

int siginterrupt(int sig, int flag) {
    struct sigaction act;
    if (sigaction(sig, NULL, &act) < 0)
        return -1;
    if (flag) {
        interrupting = interrupting | (1U << (sig - 1));
        act.sa_flags = act.sa_flags & ~(unsigned long)SA_RESTART;
    } else {
        interrupting = interrupting & ~(1U << (sig - 1));
        act.sa_flags = act.sa_flags | SA_RESTART;
    }
    return sigaction(sig, &act, NULL);
}

int sigpending(sigset_t *set) {
    return ret(__syscall(136, (word)set, 8, 0, 0, 0));
}

/* What a signal says of itself: 128 octets (os/interface.md §5). */
int sigtimedwait(const sigset_t *set, siginfo_t *info, const struct timespec *time) {
    return ret(__syscall(137, (word)set, (word)info, (word)time, 8, 0));
}

int sigwaitinfo(const sigset_t *set, siginfo_t *info) {
    return sigtimedwait(set, info, NULL);
}

int sigwait(const sigset_t *set, int *sig) {
    word r;
    do {
        r = __syscall(137, (word)set, 0, 0, 8, 0);
    } while (r == -EINTR);
    if (r < 0)
        return (int)-r;
    *sig = (int)r;
    return 0;
}

int pause(void) {
    sigset_t now;
    sigprocmask(SIG_BLOCK, NULL, &now);
    return sigsuspend(&now);
}

int sigaltstack(const stack_t *ss, stack_t *old) {
    return ret(__syscall(132, (word)ss, (word)old, 0, 0, 0));
}

struct itimerval_k {
    long interval_sec, interval_usec, value_sec, value_usec;
};

unsigned int alarm(unsigned int seconds) {
    struct itimerval_k next = {0, 0, (long)seconds, 0};
    struct itimerval_k old;
    if (__syscall(103, 0, (word)&next, (word)&old, 0, 0) < 0)
        return 0;
    return (unsigned int)(old.value_sec + (old.value_usec > 0));
}

static int valid(int sig) {
    if (sig <= 0 || sig >= NSIG) {
        errno = EINVAL;
        return 0;
    }
    return 1;
}

int sigemptyset(sigset_t *set) {
    *set = 0;
    return 0;
}

int sigfillset(sigset_t *set) {
    *set = 0x7fffffff;
    return 0;
}

int sigaddset(sigset_t *set, int sig) {
    if (!valid(sig))
        return -1;
    *set = *set | (1UL << (sig - 1));
    return 0;
}

int sigdelset(sigset_t *set, int sig) {
    if (!valid(sig))
        return -1;
    *set = *set & ~(1UL << (sig - 1));
    return 0;
}

int sigismember(const sigset_t *set, int sig) {
    if (!valid(sig))
        return -1;
    return (int)((*set >> (sig - 1)) & 1);
}

static const char *const names[] = {"EXIT", "HUP", "INT", "QUIT", "ILL", "TRAP", "ABRT", "BUS",
                                    "FPE", "KILL", "USR1", "SEGV", "USR2", "PIPE", "ALRM",
                                    "TERM", "", "CHLD", "CONT", "STOP", "TSTP", "TTIN", "TTOU",
                                    "URG", "", "", "", "", "WINCH"};

int sig2str(int sig, char *name) {
    if (sig < 0 || sig > SIGWINCH || names[sig][0] == 0)
        return -1;
    strcpy(name, names[sig]);
    return 0;
}

int str2sig(const char *name, int *sig) {
    if (*name >= '0' && *name <= '9') {
        char *end;
        long n = strtol(name, &end, 10);
        if (*end != 0 || n >= NSIG)
            return -1;
        *sig = (int)n;
        return 0;
    }
    for (int i = 0; i <= SIGWINCH; i++) {
        if (names[i][0] != 0 && strcmp(names[i], name) == 0) {
            *sig = i;
            return 0;
        }
    }
    return -1;
}

int setpgid(pid_t pid, pid_t pgid) {
    return ret(__syscall(154, pid, pgid, 0, 0, 0));
}

pid_t getpgid(pid_t pid) {
    return (pid_t)ret(__syscall(155, pid, 0, 0, 0, 0));
}

pid_t getsid(pid_t pid) {
    return (pid_t)ret(__syscall(156, pid, 0, 0, 0, 0));
}

pid_t setsid(void) {
    return (pid_t)ret(__syscall(157, 0, 0, 0, 0, 0));
}

pid_t getpgrp(void) {
    return getpgid(0);
}

pid_t tcgetpgrp(int fd) {
    int pgid = 0;
    if (ret(__syscall(29, fd, TIOCGPGRP, (word)&pgid, 0, 0)) < 0)
        return -1;
    return (pid_t)pgid;
}

int tcsetpgrp(int fd, pid_t pgid) {
    int v = (int)pgid;
    return ret(__syscall(29, fd, TIOCSPGRP, (word)&v, 0, 0));
}

pid_t tcgetsid(int fd) {
    int sid = 0;
    if (ret(__syscall(29, fd, TIOCGSID, (word)&sid, 0, 0)) < 0)
        return -1;
    return (pid_t)sid;
}

/* Of sigsetjmp, before setjmp, and siglongjmp. */
void __keep_signals(sigjmp_buf env, int save) {
    env->saved = save;
    if (save)
        sigprocmask(SIG_BLOCK, NULL, &env->signals);
}

_Noreturn void siglongjmp(sigjmp_buf env, int value) {
    if (env->saved)
        sigprocmask(SIG_SETMASK, &env->signals, NULL);
    longjmp(env, value);
}

void psignal(int sig, const char *s) {
    if (s != NULL && *s != 0)
        fprintf(stderr, "%s: ", s);
    fprintf(stderr, "%s\n", strsignal(sig));
}

void psiginfo(const siginfo_t *info, const char *s) {
    psignal(info->si_signo, s);
}
