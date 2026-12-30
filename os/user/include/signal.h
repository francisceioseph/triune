/* <signal.h>: signals, with Linux's numbers (ADR-0045, ADR-0088). Signals
   1 … 31 exist. */
#ifndef _SIGNAL_H
#define _SIGNAL_H
#include <sys/types.h>
#include <pthread.h>
#include <time.h>
#define SIGHUP 1
#define SIGINT 2
#define SIGQUIT 3
#define SIGILL 4
#define SIGTRAP 5
#define SIGABRT 6
#define SIGBUS 7
#define SIGFPE 8
#define SIGKILL 9
#define SIGUSR1 10
#define SIGSEGV 11
#define SIGUSR2 12
#define SIGPIPE 13
#define SIGALRM 14
#define SIGTERM 15
#define SIGCHLD 17
#define SIGCONT 18
#define SIGSTOP 19
#define SIGTSTP 20
#define SIGTTIN 21
#define SIGTTOU 22
#define SIGURG 23
#define SIGWINCH 28
#define NSIG 32
typedef int sig_atomic_t;
typedef unsigned long sigset_t;
typedef void (*sighandler_t)(int);
#define SIG_DFL ((sighandler_t)0)
#define SIG_IGN ((sighandler_t)1)
#define SIG_ERR ((sighandler_t)-1)
#define SA_NOCLDSTOP 1
#define SA_NOCLDWAIT 2
#define SA_SIGINFO 4
#define SA_RESTART 0x10000000
#define SA_RESTORER 0x04000000
#define SA_ONSTACK 0x08000000
#define SA_NODEFER 0x40000000
#define SA_RESETHAND 0x80000000
#define SIG_BLOCK 0
#define SIG_UNBLOCK 1
#define SIG_SETMASK 2
/* As the kernel reads it: 32 octets. */
struct sigaction {
    sighandler_t sa_handler;
    unsigned long sa_flags;
    void (*sa_restorer)(void);
    sigset_t sa_mask;
};
/* With SA_SIGINFO the handler takes three arguments. Tri-C has no unions, so
   sa_sigaction is sa_handler by another name. */
#define sa_sigaction sa_handler
/* What a handler with SA_SIGINFO gets: 128 octets (os/interface.md). */
typedef struct {
    int si_signo;
    int si_errno;
    int si_code;
    int __pad;
    pid_t si_pid;                 /* who sent it, or the child */
    uid_t si_uid;
    int si_status;                /* of SIGCHLD: the exit status or the signal */
    int __pad2;
    void *si_addr;                /* of a fault */
    char __rest[88];
} siginfo_t;
#define SI_USER 0
#define SI_KERNEL 128
#define CLD_EXITED 1
#define CLD_KILLED 2
#define CLD_STOPPED 5
#define CLD_CONTINUED 6
/* The stack that sigaltstack gives to handlers with SA_ONSTACK (ADR-0081). */
typedef struct {
    void *ss_sp;
    int ss_flags;
    size_t ss_size;
} stack_t;
#define SS_ONSTACK 1
#define SS_DISABLE 2
#define MINSIGSTKSZ 2048
#define SIGSTKSZ 8192
int sigaltstack(const stack_t *ss, stack_t *old);
int kill(pid_t pid, int sig);
int killpg(pid_t pgid, int sig);
int raise(int sig);
int sigaction(int sig, const struct sigaction *act, struct sigaction *old);
sighandler_t signal(int sig, sighandler_t handler);
int sigprocmask(int how, const sigset_t *set, sigset_t *old);
int sigsuspend(const sigset_t *set);
/* The name of a signal without SIG, and the signal that a name or a number
   means: 0, or -1 if there is none. */
#define SIG2STR_MAX 8
int sig2str(int sig, char *name);
int str2sig(const char *name, int *sig);
int sigpending(sigset_t *set);
/* These wait for a signal that is blocked, and take it. */
int sigwait(const sigset_t *set, int *sig);
int sigwaitinfo(const sigset_t *set, siginfo_t *info);
int sigtimedwait(const sigset_t *set, siginfo_t *info, const struct timespec *time);
/* These are for one thread (<pthread.h>), and return an error number. */
int pthread_kill(pthread_t t, int sig);
int pthread_sigmask(int how, const sigset_t *set, sigset_t *old);
int siginterrupt(int sig, int flag);
int sigemptyset(sigset_t *set);
int sigfillset(sigset_t *set);
int sigaddset(sigset_t *set, int sig);
int sigdelset(sigset_t *set, int sig);
int sigismember(const sigset_t *set, int sig);
void psignal(int sig, const char *s);
void psiginfo(const siginfo_t *info, const char *s);
#endif
