/* <time.h>: clocks and calendar time, in UTC only (ADR-0044). */
#ifndef _TIME_H
#define _TIME_H
#include <stddef.h>
#include <sys/types.h>
#include <sys/locale_t.h>
#define CLOCK_REALTIME 0
#define CLOCK_MONOTONIC 1
#define CLOCK_PROCESS_CPUTIME_ID 2
#define CLOCK_THREAD_CPUTIME_ID 3
#define TIMER_ABSTIME 1
#define TIME_UTC 1
#define CLOCKS_PER_SEC 1000000
#ifndef _CLOCK_T
#define _CLOCK_T
typedef long clock_t;
#endif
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
clock_t clock(void);
struct tm *gmtime(const time_t *t);
struct tm *gmtime_r(const time_t *t, struct tm *out);
/* The local time is UTC. */
struct tm *localtime(const time_t *t);
struct tm *localtime_r(const time_t *t, struct tm *out);
char *asctime(const struct tm *tm);
char *asctime_r(const struct tm *tm, char *out);
char *ctime(const time_t *t);
char *ctime_r(const time_t *t, char *out);
double difftime(time_t end, time_t start);
time_t timegm(struct tm *tm);
time_t mktime(struct tm *tm);
size_t strftime(char *s, size_t max, const char *format, const struct tm *tm);
size_t strftime_l(char *s, size_t max, const char *format, const struct tm *tm, locale_t l);
char *strptime(const char *s, const char *format, struct tm *tm);
int clock_getres(clockid_t id, struct timespec *ts);
int clock_settime(clockid_t id, const struct timespec *ts);
int clock_nanosleep(clockid_t id, int flags, const struct timespec *req, struct timespec *rem);
int clock_getcpuclockid(pid_t pid, clockid_t *id);
int timespec_get(struct timespec *ts, int base);
int timespec_getres(struct timespec *ts, int base);
/* TZ changes nothing: the names are of UTC, and the others are 0. */
void tzset(void);
extern char *tzname[2];
extern long timezone;
extern int daylight;
#endif
