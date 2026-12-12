/* The clocks and calendar time of ADR-0044, checked from C. The machine
   starts at 2025-12-10 00:00:00 UTC. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

static void show_time(time_t t) {
    char buf[96];
    strftime(buf, sizeof buf, "%a %b %e %H:%M:%S %Z %Y|%F %T|%j|%s|%D", gmtime(&t));
    printf("%ld: %s\n", (long)t, buf);
}

static long millis(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

int main(void) {
    show_time(0);
    show_time(-1);
    show_time(951782400);
    show_time(1765324800);
    show_time(4102444799);
    struct tm tm;
    time_t t = 1765324800 + 86399;
    gmtime_r(&t, &tm);
    printf("timegm: %d\n", timegm(&tm) == t);

    time_t now = time(NULL);
    printf("now is today: %d\n", now >= 1765324800 && now < 1765324800 + 60);
    struct timespec real;
    clock_gettime(CLOCK_REALTIME, &real);
    printf("nanoseconds in range: %d\n", real.tv_nsec >= 0 && real.tv_nsec < 1000000000);
    printf("bad clock: %d %s\n", clock_gettime(7, &real), strerror(errno));

    long before = millis();
    struct timespec quarter = {0, 250000000};
    int r = nanosleep(&quarter, NULL);
    long slept = millis() - before;
    printf("nanosleep: %d, slept a quarter: %d\n", r, slept >= 250 && slept < 300);
    before = millis();
    printf("sleep: %u\n", sleep(1));
    slept = millis() - before;
    printf("slept a second: %d\n", slept >= 1000 && slept < 1050);
    struct timespec bad = {0, 1000000000};
    printf("bad nanosleep: %d %s\n", nanosleep(&bad, NULL), strerror(errno));

    int fd = open("/f", O_WRONLY | O_CREAT, 0644);
    close(fd);
    struct stat st;
    stat("/f", &st);
    printf("new file is from today: %d\n", st.st_mtime >= 1765324800 && st.st_mtime < 1765324800 + 60);
    struct timespec times[2] = {{0, UTIME_OMIT}, {951782400, 0}};
    printf("utimensat: %d\n", utimensat(-100, "/f", times, 0));
    stat("/f", &st);
    printf("mtime: %ld\n", (long)st.st_mtime);
    times[1].tv_nsec = UTIME_OMIT;
    utimensat(-100, "/f", times, 0);
    stat("/f", &st);
    printf("omitted: %ld\n", (long)st.st_mtime);
    utimensat(-100, "/f", NULL, 0);
    stat("/f", &st);
    printf("touched today: %d\n", st.st_mtime >= 1765324800 && st.st_mtime < 1765324800 + 60);
    printf("missing: %d %s\n", utimensat(-100, "/g", NULL, 0), strerror(errno));
    stat("/dev/console", &st);
    printf("console from 1970: %ld\n", (long)st.st_mtime);
    return 0;
}
