/* <sched.h>: giving the hart to another. Who runs is decided by the kernel, with
   nice (ADR-0113): there are no policies to choose from. */
#ifndef _SCHED_H
#define _SCHED_H
int sched_yield(void);
#endif
