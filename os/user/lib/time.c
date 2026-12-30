/* time.c: clocks and calendar time (ADR-0044). Triune OS keeps no time
   zones: every calendar time is UTC. */
#include <errno.h>
#include <poll.h>
#include <stddef.h>
#include <stdio.h>
#include <sys/resource.h>
#include <sys/time.h>
#include <sys/times.h>
#include <time.h>
#include <unistd.h>

typedef __tword word;
word __syscall(word n, word a, word b, word c, word d, word e);

static int ret(word r) {
    if (r < 0) {
        errno = (int)-r;
        return -1;
    }
    return (int)r;
}

int clock_gettime(clockid_t id, struct timespec *ts) {
    return ret(__syscall(113, (word)id, (word)ts, 0, 0, 0));
}

int gettimeofday(struct timeval *tv, void *zone) {
    (void)zone;
    struct timespec ts;
    if (clock_gettime(CLOCK_REALTIME, &ts) < 0)
        return -1;
    tv->tv_sec = ts.tv_sec;
    tv->tv_usec = ts.tv_nsec / 1000;
    return 0;
}

int nanosleep(const struct timespec *req, struct timespec *rem) {
    return ret(__syscall(101, (word)req, (word)rem, 0, 0, 0));
}

int ppoll(struct pollfd *fds, nfds_t n, const struct timespec *time, const sigset_t *mask) {
    return ret(__syscall(73, (word)fds, (word)n, (word)time, (word)mask, 8));
}

/* poll(fds, n, timeout): ppoll, with the timeout in milliseconds
   (ADR-0055). */
int poll(struct pollfd *fds, nfds_t n, int timeout) {
    struct timespec ts;
    struct timespec *t = NULL;
    if (timeout >= 0) {
        ts.tv_sec = timeout / 1000;
        ts.tv_nsec = (long)(timeout % 1000) * 1000000;
        t = &ts;
    }
    return ppoll(fds, n, t, NULL);
}

time_t time(time_t *t) {
    struct timespec ts;
    if (clock_gettime(CLOCK_REALTIME, &ts) < 0)
        return -1;
    if (t != NULL)
        *t = ts.tv_sec;
    return ts.tv_sec;
}

clock_t clock(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &ts) < 0)
        return -1;
    return ts.tv_sec * CLOCKS_PER_SEC + ts.tv_nsec / 1000;
}

/* Hundredths of a second. */
static clock_t hundredths(int who) {
    struct rusage r;
    getrusage(who, &r);
    return r.ru_utime.tv_sec * 100 + r.ru_utime.tv_usec / 10000;
}

clock_t times(struct tms *t) {
    if (t != NULL) {
        t->tms_utime = hundredths(RUSAGE_SELF);
        t->tms_cutime = hundredths(RUSAGE_CHILDREN);
        t->tms_stime = 0;
        t->tms_cstime = 0;
    }
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 100 + ts.tv_nsec / 10000000;
}

unsigned int sleep(unsigned int seconds) {
    struct timespec ts;
    ts.tv_sec = seconds;
    ts.tv_nsec = 0;
    return nanosleep(&ts, NULL) < 0 ? seconds : 0;
}

/* The days from 1970-01-01 to year-month-day, by Howard Hinnant's
   algorithm for the proleptic Gregorian calendar; month is 1 … 12. In
   words, which TRIUNE divides in one instruction (spec §11.1). */
static word days_from_civil(word y, word m, word d) {
    if (m <= 2)
        y = y - 1;
    word era = (y >= 0 ? y : y - 399) / 400;
    word yoe = y - era * 400;
    word mp = m > 2 ? m - 3 : m + 9;
    word doy = (153 * mp + 2) / 5 + d - 1;
    word doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    return era * 146097 + doe - 719468;
}

struct tm *gmtime_r(const time_t *t, struct tm *out) {
    word secs = (word)*t;
    word days = secs / 86400;
    word rem = secs % 86400;
    if (rem < 0) {
        rem = rem + 86400;
        days = days - 1;
    }
    out->tm_hour = (int)(rem / 3600);
    out->tm_min = (int)(rem % 3600 / 60);
    out->tm_sec = (int)(rem % 60);
    word wday = (days + 4) % 7;   /* 1970-01-01 was a Thursday */
    out->tm_wday = (int)(wday < 0 ? wday + 7 : wday);
    word z = days + 719468;
    word era = (z >= 0 ? z : z - 146096) / 146097;
    word doe = z - era * 146097;
    word yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    word y = yoe + era * 400;
    word doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    word mp = (5 * doy + 2) / 153;
    word d = doy - (153 * mp + 2) / 5 + 1;
    word m = mp < 10 ? mp + 3 : mp - 9;
    if (m <= 2)
        y = y + 1;
    out->tm_year = (int)(y - 1900);
    out->tm_mon = (int)(m - 1);
    out->tm_mday = (int)d;
    out->tm_yday = (int)(days - days_from_civil(y, 1, 1));
    out->tm_isdst = 0;
    return out;
}

struct tm *gmtime(const time_t *t) {
    static struct tm tm;
    return gmtime_r(t, &tm);
}

struct tm *localtime_r(const time_t *t, struct tm *out) {
    return gmtime_r(t, out);
}

struct tm *localtime(const time_t *t) {
    return gmtime(t);
}

double difftime(time_t end, time_t start) {
    return (double)(end - start);
}

/* The month may be out of its range: a year has twelve. */
time_t timegm(struct tm *tm) {
    word year = (word)tm->tm_year + 1900 + (word)tm->tm_mon / 12;
    word month = (word)tm->tm_mon % 12;
    if (month < 0) {
        month = month + 12;
        year = year - 1;
    }
    word days = days_from_civil(year, month + 1, 1) + (word)tm->tm_mday - 1;
    return (time_t)(days * 86400 + (word)tm->tm_hour * 3600 + (word)tm->tm_min * 60 + (word)tm->tm_sec);
}

/* The time here is UTC. As POSIX says, tm gets the fields that belong together. */
time_t mktime(struct tm *tm) {
    time_t t = timegm(tm);
    gmtime_r(&t, tm);
    return t;
}

static const char *const days[7] = {"Sunday", "Monday", "Tuesday", "Wednesday",
                                    "Thursday", "Friday", "Saturday"};
static const char *const months[12] = {"January", "February", "March", "April", "May", "June",
                                       "July", "August", "September", "October", "November",
                                       "December"};

char *asctime_r(const struct tm *tm, char *out) {
    sprintf(out, "%.3s %.3s%3d %.2d:%.2d:%.2d %d\n", days[tm->tm_wday % 7], months[tm->tm_mon % 12],
            tm->tm_mday, tm->tm_hour, tm->tm_min, tm->tm_sec, tm->tm_year + 1900);
    return out;
}

char *asctime(const struct tm *tm) {
    static char out[40];
    return asctime_r(tm, out);
}

char *ctime_r(const time_t *t, char *out) {
    struct tm tm;
    return asctime_r(gmtime_r(t, &tm), out);
}

char *ctime(const time_t *t) {
    return asctime(gmtime(t));
}

/* Appends s to out, of size max, at *n; returns 0 if it does not fit. */
static int put(char *out, size_t max, size_t *n, const char *s) {
    while (*s != 0) {
        if (*n + 1 >= max)
            return 0;
        out[(*n)++] = *s++;
    }
    return 1;
}

/* Appends v in decimal, at least width digits, padded with pad. */
static int number(char *out, size_t max, size_t *n, long value, int width, char pad) {
    word v = (word)value;
    char buf[24];
    int i = 23;
    buf[i] = 0;
    int neg = v < 0;
    if (neg)
        v = -v;
    do {
        buf[--i] = (char)('0' + v % 10);
        v = v / 10;
        width--;
    } while (v != 0);
    while (width-- > 0)
        buf[--i] = pad;
    if (neg)
        buf[--i] = '-';
    return put(out, max, n, buf + i);
}

/* Appends the first three letters of a name. */
static int three(char *out, size_t max, size_t *n, const char *name) {
    char s[4] = {name[0], name[1], name[2], 0};
    return put(out, max, n, s);
}

/* The week of ISO 8601 that a day is in, and in *year the year of that week: the one
   that has its Thursday. */
static int iso_week(const struct tm *tm, int *year) {
    int since_monday = (tm->tm_wday + 6) % 7;
    int thursday = tm->tm_yday - since_monday + 3;
    word y = (word)tm->tm_year + 1900;
    if (thursday < 0) {
        y = y - 1;
        thursday += (int)(days_from_civil(y + 1, 1, 1) - days_from_civil(y, 1, 1));
    } else {
        int length = (int)(days_from_civil(y + 1, 1, 1) - days_from_civil(y, 1, 1));
        if (thursday >= length) {
            y = y + 1;
            thursday -= length;
        }
    }
    *year = (int)y;
    return thursday / 7 + 1;
}

/* Appends tm in format, for %F, %T and %D. */
static int nested(char *out, size_t max, size_t *n, const char *format, const struct tm *tm) {
    size_t k = strftime(out + *n, max - *n, format, tm);
    *n = *n + k;
    return k > 0;
}

/* Knows every conversion of C11, and %s. E and O change nothing in the locale C. */
size_t strftime(char *s, size_t max, const char *format, const struct tm *tm) {
    size_t n = 0;
    int ok = 1;
    for (const char *f = format; ok && *f != 0; f++) {
        char one[2] = {*f, 0};
        if (*f != '%') {
            ok = put(s, max, &n, one);
            continue;
        }
        f++;
        if ((*f == 'E' || *f == 'O') && f[1] != 0)
            f++;
        int year;
        switch (*f) {
        case 'a': ok = three(s, max, &n, days[tm->tm_wday % 7]); break;
        case 'A': ok = put(s, max, &n, days[tm->tm_wday % 7]); break;
        case 'b':
        case 'h': ok = three(s, max, &n, months[tm->tm_mon % 12]); break;
        case 'B': ok = put(s, max, &n, months[tm->tm_mon % 12]); break;
        case 'c': ok = nested(s, max, &n, "%a %b %e %H:%M:%S %Y", tm); break;
        case 'C': ok = number(s, max, &n, (tm->tm_year + 1900) / 100, 2, '0'); break;
        case 'g':
            iso_week(tm, &year);
            ok = number(s, max, &n, year % 100, 2, '0');
            break;
        case 'G':
            iso_week(tm, &year);
            ok = number(s, max, &n, year, 1, '0');
            break;
        case 'V': ok = number(s, max, &n, iso_week(tm, &year), 2, '0'); break;
        case 'U': ok = number(s, max, &n, (tm->tm_yday + 7 - tm->tm_wday) / 7, 2, '0'); break;
        case 'W':
            ok = number(s, max, &n, (tm->tm_yday + 7 - (tm->tm_wday + 6) % 7) / 7, 2, '0');
            break;
        case 'u': ok = number(s, max, &n, (tm->tm_wday + 6) % 7 + 1, 1, '0'); break;
        case 'w': ok = number(s, max, &n, tm->tm_wday, 1, '0'); break;
        case 'I': ok = number(s, max, &n, (tm->tm_hour + 11) % 12 + 1, 2, '0'); break;
        case 'p': ok = put(s, max, &n, tm->tm_hour < 12 ? "AM" : "PM"); break;
        case 'r': ok = nested(s, max, &n, "%I:%M:%S %p", tm); break;
        case 'R': ok = nested(s, max, &n, "%H:%M", tm); break;
        case 'X': ok = nested(s, max, &n, "%H:%M:%S", tm); break;
        case 'x': ok = nested(s, max, &n, "%m/%d/%y", tm); break;
        case 'z': ok = put(s, max, &n, "+0000"); break;
        case 'd': ok = number(s, max, &n, tm->tm_mday, 2, '0'); break;
        case 'e': ok = number(s, max, &n, tm->tm_mday, 2, ' '); break;
        case 'H': ok = number(s, max, &n, tm->tm_hour, 2, '0'); break;
        case 'M': ok = number(s, max, &n, tm->tm_min, 2, '0'); break;
        case 'S': ok = number(s, max, &n, tm->tm_sec, 2, '0'); break;
        case 'Y': ok = number(s, max, &n, (long)tm->tm_year + 1900, 1, '0'); break;
        case 'y': ok = number(s, max, &n, (tm->tm_year + 1900) % 100, 2, '0'); break;
        case 'm': ok = number(s, max, &n, tm->tm_mon + 1, 2, '0'); break;
        case 'j': ok = number(s, max, &n, tm->tm_yday + 1, 3, '0'); break;
        case 's': {
            struct tm copy = *tm;
            ok = number(s, max, &n, timegm(&copy), 1, '0');
            break;
        }
        case 'F': ok = nested(s, max, &n, "%Y-%m-%d", tm); break;
        case 'T': ok = nested(s, max, &n, "%H:%M:%S", tm); break;
        case 'D': ok = nested(s, max, &n, "%m/%d/%y", tm); break;
        case 'Z': ok = put(s, max, &n, "UTC"); break;
        case 'n': ok = put(s, max, &n, "\n"); break;
        case 't': ok = put(s, max, &n, "\t"); break;
        case '%': ok = put(s, max, &n, "%"); break;
        case 0: f--; break;
        default: {
            char two[3] = {'%', *f, 0};
            ok = put(s, max, &n, two);
        }
        }
    }
    if (!ok || n >= max)
        return 0;
    s[n] = 0;
    return n;
}
