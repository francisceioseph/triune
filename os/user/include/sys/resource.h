/* <sys/resource.h>: what a process used. The kernel counts page faults
   (ADR-0080), the time, all of it in ru_utime (ADR-0092), the blocks of the disk
   and how often it stopped (ADR-0121); the other fields are 0. */
#ifndef _SYS_RESOURCE_H
#define _SYS_RESOURCE_H
#include <sys/time.h>
#define RUSAGE_SELF 0
#define RUSAGE_CHILDREN -1
struct rusage {
    struct timeval ru_utime;
    struct timeval ru_stime;
    long ru_maxrss;
    long ru_ixrss;
    long ru_idrss;
    long ru_isrss;
    long ru_minflt;               /* faults that did not read the disk */
    long ru_majflt;               /* faults that did */
    long ru_nswap;
    long ru_inblock;              /* blocks that it read from the disk */
    long ru_oublock;              /* and that it wrote */
    long ru_msgsnd;
    long ru_msgrcv;
    long ru_nsignals;
    long ru_nvcsw;                /* how often it waited for something */
    long ru_nivcsw;               /* and how often another took its place */
};
int getrusage(int who, struct rusage *r);

/* How nice processes are: from -20, which want the processor most, to 19
   (ADR-0113). */
#define PRIO_PROCESS 0
#define PRIO_PGRP 1
#define PRIO_USER 2
#define PRIO_MIN -20
#define PRIO_MAX 20
int getpriority(int which, id_t who);
int setpriority(int which, id_t who, int value);
/* The limits of os/interface.md §6, which nobody can change: setrlimit takes only what
   is there already. */
typedef unsigned long rlim_t;
struct rlimit {
    rlim_t rlim_cur;
    rlim_t rlim_max;
};
#define RLIM_INFINITY (~0UL)
#define RLIM_SAVED_CUR RLIM_INFINITY
#define RLIM_SAVED_MAX RLIM_INFINITY
#define RLIMIT_CPU 0
#define RLIMIT_FSIZE 1
#define RLIMIT_DATA 2
#define RLIMIT_STACK 3
#define RLIMIT_CORE 4
#define RLIMIT_NPROC 6
#define RLIMIT_NOFILE 7
#define RLIMIT_AS 9
int getrlimit(int what, struct rlimit *r);
int setrlimit(int what, const struct rlimit *r);
#endif
