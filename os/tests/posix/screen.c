/* The screen, the pointer and poll of ADR-0055, checked from C. The test
   reads the picture through System, and sends pointer events once the
   program has written "ready". */
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/screen.h>
#include <unistd.h>

static __tword list[64];
static int n;

static void w(__tword v) {
    list[n++] = v;
}

/* Puts count trytes after the words, padded to a whole word. */
static void trytes(const __tryte *t, int count) {
    __tryte *p = (__tryte *)&list[n];
    for (int i = 0; i < count; i++)
        p[i] = t[i];
    for (int i = count; i % 3 != 0; i++)
        p[i] = 0;
    n = n + (count + 2) / 3;
}

static long flush(int fd) {
    long r = write(fd, list, (size_t)n * 3);
    n = 0;
    return r;
}

int main(void) {
    int screen = open("/dev/screen", O_WRONLY);
    int pointer = open("/dev/pointer", O_RDONLY);
    struct screen_size size;
    int r = ioctl(screen, SCREEN_SIZE, &size);
    printf("size: %d %dx%d\n", r, (int)size.width, (int)size.height);

    __tword black = SCREEN_PIXEL(-13, -13, -13);
    __tword white = SCREEN_PIXEL(13, 13, 13);
    w(SCREEN_FILL), w(0), w(0), w(1024), w(768), w(black), w(SCREEN_OPAQUE);
    w(SCREEN_FILL), w(10), w(20), w(3), w(2), w(white), w(SCREEN_OPAQUE);
    /* A mask of 3 × 1: trits 1, −1, 0, the tryte 1 − 3 = −2. */
    w(SCREEN_GLYPH), w(3), w(1), w(0), w(0), w(SCREEN_PIXEL(13, -13, -13)),
        w(SCREEN_PIXEL(-13, 13, -13));
    __tryte mask[1] = {-2};
    trytes(mask, 1);
    w(SCREEN_IMAGE), w(2), w(2), w(100), w(100), w(SCREEN_OPAQUE);
    __tryte pixels[4] = {1, 2, 3, 4};
    trytes(pixels, 4);
    w(SCREEN_COPY), w(100), w(100), w(2), w(2), w(200), w(200), w(SCREEN_OPAQUE);
    w(SCREEN_FILL), w(300), w(300), w(1), w(1), w(white), w(9);
    w(SCREEN_END);
    int words = n;
    printf("draw: %ld of %d\n", flush(screen), words * 3);

    w(SCREEN_FILL), w(0), w(0), w(1), w(1), w(white), w(28);
    long bad = flush(screen);
    printf("bad weight: %ld %s\n", bad, bad < 0 ? strerror(errno) : "");
    w(9);
    bad = flush(screen);
    printf("bad command: %ld %s\n", bad, bad < 0 ? strerror(errno) : "");

    struct screen_cursor cursor;
    cursor.hot_x = 1;
    cursor.hot_y = 1;
    for (int i = 0; i < 29; i++)
        cursor.mask[i] = 0;
    cursor.mask[0] = 1;
    printf("cursor: %d\n", ioctl(screen, SCREEN_CURSOR, &cursor));

    struct pollfd fds[2];
    fds[0].fd = 0;
    fds[0].events = POLLIN;
    fds[1].fd = pointer;
    fds[1].events = POLLIN;
    int ready = poll(fds, 2, 100);
    printf("nothing yet: %d %d %d\n", ready, fds[0].revents, fds[1].revents);
    printf("ready\n");
    fflush(stdout);
    ready = poll(fds, 2, -1);
    printf("pointer: %d %d %d\n", ready, fds[0].revents, fds[1].revents);
    struct pointer_event e[4];
    long got = read(pointer, e, sizeof e);
    for (long i = 0; i < got / 15; i++)
        printf("event %d at %d,%d button %d buttons %d\n", (int)e[i].kind, (int)e[i].x,
               (int)e[i].y, (int)e[i].button, (int)e[i].buttons);
    return 0;
}
