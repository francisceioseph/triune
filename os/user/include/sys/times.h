/* <sys/times.h>: the time that processes ran, in units of which there are
   sysconf(_SC_CLK_TCK), 100, in a second. The kernel does not tell the program's
   from its own: tms_stime and tms_cstime are 0 (ADR-0092). */
#ifndef _SYS_TIMES_H
#define _SYS_TIMES_H
#include <sys/types.h>
#ifndef _CLOCK_T
#define _CLOCK_T
typedef long clock_t;
#endif
struct tms {
    clock_t tms_utime, tms_stime;
    clock_t tms_cutime, tms_cstime;
};
clock_t times(struct tms *t);
#endif
