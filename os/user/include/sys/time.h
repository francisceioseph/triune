/* <sys/time.h>: the time in microseconds. */
#ifndef _SYS_TIME_H
#define _SYS_TIME_H
#include <time.h>
struct timeval {
    time_t tv_sec;
    long tv_usec;
};
int gettimeofday(struct timeval *tv, void *zone);
int utimes(const char *path, const struct timeval times[2]);
#endif
