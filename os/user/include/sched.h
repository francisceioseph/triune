/* <sched.h>: giving the hart to another, and policies. Who runs is decided by the
   kernel, with nice (ADR-0113): every process and thread has SCHED_OTHER, with the only
   priority 0, and none can take another policy. */
#ifndef _SCHED_H
#define _SCHED_H
#include <sys/types.h>
#include <time.h>
struct sched_param {
    int sched_priority;
};
#define SCHED_OTHER 0
#define SCHED_FIFO 1
#define SCHED_RR 2
int sched_yield(void);
int sched_get_priority_max(int policy);
int sched_get_priority_min(int policy);
int sched_getscheduler(pid_t pid);
int sched_setscheduler(pid_t pid, int policy, const struct sched_param *param);
int sched_getparam(pid_t pid, struct sched_param *param);
int sched_setparam(pid_t pid, const struct sched_param *param);
int sched_rr_get_interval(pid_t pid, struct timespec *ts);
#endif
