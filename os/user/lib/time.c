/* time.c: clocks and calendar time (ADR-0044). Triune OS keeps no time
   zones: every calendar time is UTC. */
#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stddef.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/resource.h>
#include <sys/stat.h>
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

/* Every hart's clock ticks as often, whichever clock is asked. */
int clock_getres(clockid_t id, struct timespec *ts) {
    return ret(__syscall(114, (word)id, (word)ts, 0, 0, 0));
}

int clock_settime(clockid_t id, const struct timespec *ts) {
    return ret(__syscall(112, (word)id, (word)ts, 0, 0, 0));
}

/* The clock of another process cannot be asked. */
int clock_getcpuclockid(pid_t pid, clockid_t *id) {
    if (pid != 0 && pid != getpid())
        return kill(pid, 0) < 0 && errno == ESRCH ? ESRCH : EPERM;
    *id = CLOCK_PROCESS_CPUTIME_ID;
    return 0;
}

int clock_nanosleep(clockid_t id, int flags, const struct timespec *req, struct timespec *rem) {
    if (id != CLOCK_REALTIME && id != CLOCK_MONOTONIC)
        return id == CLOCK_PROCESS_CPUTIME_ID ? ENOTSUP : EINVAL;
    int before = errno, e = 0;
    struct timespec left = *req;
    if (req->tv_nsec < 0 || req->tv_nsec >= 1000000000 || (!(flags & TIMER_ABSTIME) && req->tv_sec < 0))
        return EINVAL;
    for (;;) {
        if (flags & TIMER_ABSTIME) {
            clock_gettime(id, &left);
            left.tv_sec = req->tv_sec - left.tv_sec;
            left.tv_nsec = req->tv_nsec - left.tv_nsec;
            if (left.tv_nsec < 0) {
                left.tv_nsec += 1000000000;
                left.tv_sec--;
            }
            if (left.tv_sec < 0 || (left.tv_sec == 0 && left.tv_nsec == 0))
                break;
        }
        e = nanosleep(&left, flags & TIMER_ABSTIME ? NULL : rem) < 0 ? errno : 0;
        if (e != 0 || !(flags & TIMER_ABSTIME))
            break;
    }
    errno = before;
    return e;
}

int timespec_get(struct timespec *ts, int base) {
    return base == TIME_UTC && clock_gettime(CLOCK_REALTIME, ts) == 0 ? base : 0;
}

int timespec_getres(struct timespec *ts, int base) {
    return base == TIME_UTC && (ts == NULL || clock_getres(CLOCK_REALTIME, ts) == 0) ? base : 0;
}

char *tzname[2] = {"UTC", "UTC"};
long timezone;
int daylight;

void tzset(void) {
}

int utimes(const char *path, const struct timeval times[2]) {
    struct timespec ts[2];
    for (int i = 0; times != NULL && i < 2; i++) {
        ts[i].tv_sec = times[i].tv_sec;
        ts[i].tv_nsec = times[i].tv_usec * 1000;
    }
    return utimensat(AT_FDCWD, path, times == NULL ? NULL : ts, 0);
}

/* Reads a number of at most width digits from low to high; NULL if there is none. */
static const char *digits(const char *s, int width, int low, int high, int *to) {
    int v = 0, n = 0;
    while (isspace((unsigned char)*s))
        s++;
    while (n < width && isdigit((unsigned char)s[n]))
        v = v * 10 + (s[n++] - '0');
    if (n == 0 || v < low || v > high)
        return NULL;
    *to = v;
    return s + n;
}

/* Reads one of n names, whole or its first three letters. */
static const char *one_of(const char *s, const char *const *names, int n, int *to) {
    for (int i = 0; i < n; i++) {
        size_t whole = strlen(names[i]);
        size_t m = strncasecmp(s, names[i], whole) == 0 ? whole : 3;
        if (strncasecmp(s, names[i], m) == 0) {
            *to = i;
            return s + m;
        }
    }
    return NULL;
}

/* What strptime saw of a date in pieces. */
struct pieces {
    int century, in_century, afternoon;     /* or -1 */
    int year, month, day, yday, wday, week, monday;
};

static const char *parse(const char *s, const char *f, struct tm *tm, struct pieces *p) {
    int v;
    for (; *f != 0 && s != NULL; f++) {
        if (isspace((unsigned char)*f)) {
            while (isspace((unsigned char)*s))
                s++;
            continue;
        }
        if (*f != '%') {
            if (*s++ != *f)
                return NULL;
            continue;
        }
        f++;
        if ((*f == 'E' || *f == 'O') && f[1] != 0)
            f++;
        switch (*f) {
        case '%':
            if (*s++ != '%')
                return NULL;
            break;
        case 'a':
        case 'A': s = one_of(s, days, 7, &tm->tm_wday); p->wday = 1; break;
        case 'b':
        case 'B':
        case 'h': s = one_of(s, months, 12, &tm->tm_mon); p->month = 1; break;
        case 'c': s = parse(s, "%a %b %e %H:%M:%S %Y", tm, p); break;
        case 'C': s = digits(s, 2, 0, 99, &p->century); break;
        case 'd':
        case 'e': s = digits(s, 2, 1, 31, &tm->tm_mday); p->day = 1; break;
        case 'D':
        case 'x': s = parse(s, "%m/%d/%y", tm, p); break;
        case 'F': s = parse(s, "%Y-%m-%d", tm, p); break;
        case 'H': s = digits(s, 2, 0, 23, &tm->tm_hour); break;
        case 'I':
            s = digits(s, 2, 1, 12, &v);
            if (s != NULL)
                tm->tm_hour = v % 12;
            break;
        case 'j':
            s = digits(s, 3, 1, 366, &v);
            if (s != NULL)
                tm->tm_yday = v - 1;
            p->yday = 1;
            break;
        case 'm':
            s = digits(s, 2, 1, 12, &v);
            if (s != NULL)
                tm->tm_mon = v - 1;
            p->month = 1;
            break;
        case 'M': s = digits(s, 2, 0, 59, &tm->tm_min); break;
        case 'n':
        case 't':
            while (isspace((unsigned char)*s))
                s++;
            break;
        case 'p':
            p->afternoon = strncasecmp(s, "PM", 2) == 0;
            if (!p->afternoon && strncasecmp(s, "AM", 2) != 0)
                return NULL;
            s += 2;
            break;
        case 'r': s = parse(s, "%I:%M:%S %p", tm, p); break;
        case 'R': s = parse(s, "%H:%M", tm, p); break;
        case 'S': s = digits(s, 2, 0, 60, &tm->tm_sec); break;
        case 's': {
            char *end;
            time_t t = strtol(s, &end, 10);
            if (end == s)
                return NULL;
            gmtime_r(&t, tm);
            s = end;
            break;
        }
        case 'T':
        case 'X': s = parse(s, "%H:%M:%S", tm, p); break;
        case 'u':
            s = digits(s, 1, 1, 7, &v);
            if (s != NULL)
                tm->tm_wday = v % 7;
            p->wday = 1;
            break;
        case 'w': s = digits(s, 1, 0, 6, &tm->tm_wday); p->wday = 1; break;
        case 'U':
        case 'W': s = digits(s, 2, 0, 53, &p->week); p->monday = *f == 'W'; break;
        case 'y': s = digits(s, 2, 0, 99, &p->in_century); break;
        case 'Y': {
            int minus = *s == '-';
            s = digits(s + (minus || *s == '+'), 4, 0, 9999, &v);
            if (s != NULL)
                tm->tm_year = (minus ? -v : v) - 1900;
            p->year = 1;
            break;
        }
        case 'z':
            if (*s == 'Z') {
                s++;
                break;
            }
            if (*s != '+' && *s != '-')
                return NULL;
            s = digits(s + 1, 4, 0, 1400, &v);
            break;
        case 'Z':
            if (strncmp(s, "UTC", 3) != 0 && strncmp(s, "GMT", 3) != 0)
                return NULL;
            s += 3;
            break;
        default: return NULL;
        }
    }
    return s;
}

/* The fields of tm that s says nothing of stay, but for those that follow from the
   others: the day of the year and of the week from a date, and a date from the day of
   the year or from a week and its day. */
char *strptime(const char *s, const char *format, struct tm *tm) {
    struct pieces p = {-1, -1, -1, 0, 0, 0, 0, 0, -1, 0};
    s = parse(s, format, tm, &p);
    if (s == NULL)
        return NULL;
    if (p.afternoon >= 0)
        tm->tm_hour = tm->tm_hour % 12 + 12 * p.afternoon;
    if (p.in_century >= 0)
        tm->tm_year = p.century >= 0 ? p.century * 100 + p.in_century - 1900
                                     : p.in_century + (p.in_century < 69 ? 100 : 0);
    else if (p.century >= 0)
        tm->tm_year = p.century * 100 - 1900;
    p.year |= p.in_century >= 0 || p.century >= 0;
    word first = days_from_civil((word)tm->tm_year + 1900, 1, 1);
    if (p.year && p.week >= 0 && p.wday && !p.yday && !(p.month && p.day)) {
        word start = (first + 4 - p.monday) % 7;      /* how far 1 January is in its week */
        if (start < 0)
            start = start + 7;
        int day = p.monday ? (tm->tm_wday + 6) % 7 : tm->tm_wday;
        tm->tm_yday = (int)((start == 0 ? p.week - 1 : p.week) * 7 + day - start);
        p.yday = 1;
    }
    struct tm full;
    time_t t;
    if (p.year && p.month && p.day)
        t = (time_t)(days_from_civil((word)tm->tm_year + 1900, tm->tm_mon + 1, tm->tm_mday) * 86400);
    else if (p.year && p.yday)
        t = (time_t)((first + tm->tm_yday) * 86400);
    else
        return (char *)s;
    gmtime_r(&t, &full);
    tm->tm_year = full.tm_year;
    tm->tm_mon = full.tm_mon;
    tm->tm_mday = full.tm_mday;
    tm->tm_yday = full.tm_yday;
    tm->tm_wday = full.tm_wday;
    return (char *)s;
}

int usleep(unsigned int us) {
    struct timespec ts = {us / 1000000, us % 1000000 * 1000};
    return nanosleep(&ts, NULL);
}
