/* <time.h>: clocks and calendar time, in UTC only (ADR-0044). */
#ifndef _TIME_H
#define _TIME_H
#include <stddef.h>
#include <sys/types.h>
#define CLOCK_REALTIME 0
#define CLOCK_MONOTONIC 1
typedef int clockid_t;
struct timespec {
    time_t tv_sec;
    long tv_nsec;
};
struct tm {
    int tm_sec, tm_min, tm_hour;
    int tm_mday, tm_mon, tm_year;   /* tm_mon 0 … 11, tm_year since 1900 */
    int tm_wday, tm_yday, tm_isdst;
};
int clock_gettime(clockid_t id, struct timespec *ts);
int nanosleep(const struct timespec *req, struct timespec *rem);
time_t time(time_t *t);
struct tm *gmtime(const time_t *t);
struct tm *gmtime_r(const time_t *t, struct tm *out);
time_t timegm(struct tm *tm);
size_t strftime(char *s, size_t max, const char *format, const struct tm *tm);
#endif
