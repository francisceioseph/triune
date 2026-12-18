/* What drawing costs, in instructions: the clock counts them when the
   machine does not run in real time. */
#include <fcntl.h>
#include <stdio.h>
#include <sys/screen.h>
#include <time.h>
#include <unistd.h>

static __tword list[4000];
static int n;

static void w(__tword v) {
    list[n++] = v;
}

static long now(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 1000000 + ts.tv_nsec / 1000;
}

static void fill(int i, int size) {
    w(SCREEN_FILL), w(i), w(0), w(size), w(size), w(5), w(SCREEN_OPAQUE);
}

/* Sends the list gathered, a times, and prints what each of its commands
   took. */
static void time_list(int fd, const char *what, int commands) {
    long t = now();
    for (int i = 0; i < 100; i++)
        write(fd, list, (size_t)n * 3);
    t = now() - t;
    printf("%s: %ld us in 100 writes of %d\n", what, t, commands);
    n = 0;
}

int main(void) {
    int fd = open("/dev/screen", O_WRONLY);
    time_list(fd, "nothing", 0);
    fill(0, 1024);
    time_list(fd, "the screen", 1);
    fill(0, 10);
    time_list(fd, "one fill", 1);
    for (int i = 0; i < 100; i++)
        fill(i, 10);
    time_list(fd, "fills", 100);
    for (int i = 0; i < 100; i++) {
        w(SCREEN_GLYPH), w(7), w(16), w(i * 6), w(0), w(9), w(8);
        for (int j = 0; j < 5; j++)
            w(1234567);
    }
    time_list(fd, "glyphs", 100);
    return 0;
}
