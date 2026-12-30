/* syslog.c: <syslog.h>. There is no server for messages: they go to the end of
   /var/log/messages, if it is there and may be written. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <syslog.h>
#include <time.h>
#include <unistd.h>

static const char *name;
static int options, facility = LOG_USER, wanted = LOG_UPTO(LOG_DEBUG);

void openlog(const char *ident, int how, int from) {
    name = ident;
    options = how;
    facility = from;
}

void closelog(void) {
    name = NULL;
    options = 0;
    facility = LOG_USER;
}

int setlogmask(int mask) {
    int old = wanted;
    if (mask != 0)
        wanted = mask;
    return old;
}

/* Writes a line of the n octets at s to the file at path. */
static int add_line(const char *path, const char *s, size_t n) {
    int fd = open(path, O_WRONLY | O_APPEND | O_NOCTTY | O_CLOEXEC);
    if (fd < 0)
        return 0;
    int ok = write(fd, s, n) == (ssize_t)n;
    close(fd);
    return ok;
}

void vsyslog(int priority, const char *fmt, va_list ap) {
    int before = errno;
    if (!(wanted & LOG_MASK(priority & 7)))
        return;
    /* %m is the text of errno. */
    char format[256], line[1024], stamp[32];
    size_t k = 0;
    for (const char *p = fmt; *p != 0 && k + 2 < sizeof format; p++) {
        if (p[0] == '%' && p[1] == 'm') {
            k += strlcpy(format + k, strerror(before), sizeof format - k);
            if (k >= sizeof format)
                k = sizeof format - 1;
            p++;
        } else {
            format[k++] = *p;
            if (p[0] == '%' && p[1] == '%')
                format[k++] = *++p;
        }
    }
    format[k] = 0;
    time_t now = time(NULL);
    struct tm tm;
    strftime(stamp, sizeof stamp, "%b %e %H:%M:%S ", gmtime_r(&now, &tm));
    strcpy(line, stamp);
    size_t n = strlen(line), start = n;
    if (name != NULL)
        n += (size_t)snprintf(line + n, 80, "%.60s", name);
    if (options & LOG_PID)
        n += (size_t)snprintf(line + n, 20, "[%d]", (int)getpid());
    if (n > start)
        n += (size_t)snprintf(line + n, 3, ": ");
    int m = vsnprintf(line + n, sizeof line - n - 1, format, ap);
    n = m < 0 ? n : n + (size_t)m > sizeof line - 2 ? sizeof line - 2 : n + (size_t)m;
    if (line[n - 1] != '\n')
        line[n++] = '\n';
    if (options & LOG_PERROR)
        write(2, line + start, n - start);
    if (!add_line("/var/log/messages", line, n) && (options & LOG_CONS))
        add_line("/dev/console", line, n);
    errno = before;
}

void syslog(int priority, const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    vsyslog(priority, fmt, ap);
    va_end(ap);
}
