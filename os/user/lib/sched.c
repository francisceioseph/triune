/* sched.c: the policies of <sched.h>, of which there is one, and what <pthread.h> asks
   about them and about the clock of a thread. */
#include <errno.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <spawn.h>
#include <stddef.h>

/* The range of priorities that the standard wants for the policies that nobody can
   have here, and 0 for the one that all have. */
int sched_get_priority_max(int policy) {
    if (policy < SCHED_OTHER || policy > SCHED_RR) {
        errno = EINVAL;
        return -1;
    }
    return policy == SCHED_OTHER ? 0 : 99;
}

int sched_get_priority_min(int policy) {
    if (policy < SCHED_OTHER || policy > SCHED_RR) {
        errno = EINVAL;
        return -1;
    }
    return policy == SCHED_OTHER ? 0 : 1;
}

/* Whether there is such a process, though it be another's. */
static int lives(pid_t pid) {
    int before = errno;
    if (pid < 0) {
        errno = EINVAL;
        return 0;
    }
    if (pid == 0 || kill(pid, 0) == 0)
        return 1;
    if (errno != EPERM)
        return 0;
    errno = before;
    return 1;
}

int sched_getscheduler(pid_t pid) {
    return lives(pid) ? SCHED_OTHER : -1;
}

/* 0, or the error number of asking for a policy with a priority. */
static int wrong(int policy, int priority) {
    if (policy == SCHED_FIFO || policy == SCHED_RR)
        return priority < 1 || priority > 99 ? EINVAL : EPERM;
    return policy != SCHED_OTHER || priority != 0 ? EINVAL : 0;
}

int sched_setscheduler(pid_t pid, int policy, const struct sched_param *param) {
    if (!lives(pid))
        return -1;
    int e = wrong(policy, param->sched_priority);
    if (e != 0) {
        errno = e;
        return -1;
    }
    return SCHED_OTHER;
}

int sched_getparam(pid_t pid, struct sched_param *param) {
    if (!lives(pid))
        return -1;
    param->sched_priority = 0;
    return 0;
}

int sched_setparam(pid_t pid, const struct sched_param *param) {
    return sched_setscheduler(pid, SCHED_OTHER, param) < 0 ? -1 : 0;
}

/* The timer's interrupts are 20 000 instructions apart (os/interface.md §6), and TIME
   counts a million in a second. */
int sched_rr_get_interval(pid_t pid, struct timespec *ts) {
    if (!lives(pid))
        return -1;
    ts->tv_sec = 0;
    ts->tv_nsec = 20000000;
    return 0;
}

int pthread_getschedparam(pthread_t t, int *policy, struct sched_param *param) {
    (void)t;
    *policy = SCHED_OTHER;
    param->sched_priority = 0;
    return 0;
}

int pthread_setschedparam(pthread_t t, int policy, const struct sched_param *param) {
    (void)t;
    return wrong(policy, param->sched_priority);
}

int pthread_setschedprio(pthread_t t, int priority) {
    (void)t;
    return wrong(SCHED_OTHER, priority);
}

int pthread_attr_getschedparam(const pthread_attr_t *a, struct sched_param *param) {
    (void)a;
    param->sched_priority = 0;
    return 0;
}

/* The policy of the attributes may be set after the priority, which then waits for it:
   here only the one that is there can be asked for. */
int pthread_attr_setschedparam(pthread_attr_t *a, const struct sched_param *param) {
    (void)a;
    return param->sched_priority != 0 ? ENOTSUP : 0;
}

int pthread_attr_getschedpolicy(const pthread_attr_t *a, int *policy) {
    (void)a;
    *policy = SCHED_OTHER;
    return 0;
}

int pthread_attr_setschedpolicy(pthread_attr_t *a, int policy) {
    (void)a;
    return policy == SCHED_OTHER ? 0 : policy == SCHED_FIFO || policy == SCHED_RR ? ENOTSUP : EINVAL;
}

int pthread_attr_getinheritsched(const pthread_attr_t *a, int *how) {
    *how = a->explicit;
    return 0;
}

int pthread_attr_setinheritsched(pthread_attr_t *a, int how) {
    if (how != PTHREAD_INHERIT_SCHED && how != PTHREAD_EXPLICIT_SCHED)
        return EINVAL;
    a->explicit = how;
    return 0;
}

/* Threads are the kernel's: each competes with those of the whole system. */
int pthread_attr_getscope(const pthread_attr_t *a, int *scope) {
    (void)a;
    *scope = PTHREAD_SCOPE_SYSTEM;
    return 0;
}

int pthread_attr_setscope(pthread_attr_t *a, int scope) {
    (void)a;
    return scope == PTHREAD_SCOPE_SYSTEM ? 0 : scope == PTHREAD_SCOPE_PROCESS ? ENOTSUP : EINVAL;
}

/* The clock of another thread cannot be asked. */
int pthread_getcpuclockid(pthread_t t, clockid_t *clock) {
    if (!pthread_equal(t, pthread_self()))
        return ENOTSUP;
    *clock = CLOCK_THREAD_CPUTIME_ID;
    return 0;
}

int posix_spawnattr_getschedpolicy(const posix_spawnattr_t *a, int *policy) {
    (void)a;
    *policy = SCHED_OTHER;
    return 0;
}

int posix_spawnattr_setschedpolicy(posix_spawnattr_t *a, int policy) {
    return pthread_attr_setschedpolicy((pthread_attr_t *)a, policy);
}

int posix_spawnattr_getschedparam(const posix_spawnattr_t *a, struct sched_param *param) {
    (void)a;
    param->sched_priority = 0;
    return 0;
}

int posix_spawnattr_setschedparam(posix_spawnattr_t *a, const struct sched_param *param) {
    (void)a;
    return param->sched_priority != 0 ? EINVAL : 0;
}
