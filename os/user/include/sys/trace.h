/* <sys/trace.h>: what processes do, for one that watches them (os/interface.md
   §3, ADR-0121). Who opens /dev/trace names processes with ioctl, and reads whole
   records. */
#ifndef _SYS_TRACE_H
#define _SYS_TRACE_H
/* ioctl on /dev/trace, with the number of a process, or 0 for the caller. */
#define TRACE_CALLS 0x7501        /* its system calls, signals and end */
#define TRACE_SAMPLES 0x7502      /* where it is at each interrupt of the timer */
/* The kinds of records. */
#define TRACE_CALL 1
#define TRACE_SIGNAL 2
#define TRACE_SAMPLE 3
#define TRACE_END 4
#define TRACE_LOST 5
#define TRACE_TEXT 48             /* the most octets of a text */
struct trace_record {
    long time;                    /* in microseconds since the start of the machine */
    long took;                    /* of a call, or -1 if it does not return */
    int pid, tid;
    int kind;
    int number;                   /* of the call or the signal; the wait status of an end, or
                                     -1 if the process runs as another user now; how many
                                     records were lost */
    long args[5];                 /* of a call; of a signal its sender, and whether it is
                                     caught; of a sample pc and ra */
    long result;                  /* of a call, or -errno */
    int first, second;            /* octets of the two texts, which follow each other */
    char text[2 * TRACE_TEXT];    /* the paths of a call, or what it read or wrote; of a
                                     sample, the program */
};
#endif
