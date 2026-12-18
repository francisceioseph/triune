/* SCREEN_CLIP, and lists longer than a page (ADR-0058). Each case draws the
   same commands twice: cut by SCREEN_CLIP in one place, and whole in
   another. The test compares the two through System. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/screen.h>
#include <unistd.h>

static __tword list[3000];
static int n;

static void w(__tword v) {
    list[n++] = v;
}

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

static void fill(int x, int y, int width, int height, __tword color, int weight) {
    w(SCREEN_FILL), w(x), w(y), w(width), w(height), w(color), w(weight);
}

static __tryte mask[12];
static __tryte pixels[100];

/* One of each command, around a square of 20 × 20 at x, y, over its edges
   on every side. */
static void draw(int x, int y) {
    fill(x - 5, y - 5, 30, 30, 500, SCREEN_OPAQUE);
    for (int i = 0; i < 4; i++) {
        int gx = x - 5 + 20 * (i % 2);
        int gy = y - 5 + 20 * (i / 2);
        w(SCREEN_GLYPH), w(10), w(10), w(gx), w(gy), w(9000), w(-9000);
        trytes(mask, 12);
        w(SCREEN_IMAGE), w(10), w(10), w(gx + 3), w(gy + 4), w(9);
        trytes(pixels, 100);
        w(SCREEN_COPY), w(600), w(400), w(12), w(12), w(gx - 2), w(gy + 2), w(20);
    }
    fill(x - 3, y + 7, 40, 2, -4000, 13);
}

int main(void) {
    int screen = open("/dev/screen", O_WRONLY);
    for (int i = 0; i < 12; i++)
        mask[i] = (__tryte)(i * 1501 - 8000);
    for (int i = 0; i < 100; i++)
        pixels[i] = (__tryte)(i * 190 - 9000);
    fill(0, 0, 1024, 768, 0, SCREEN_OPAQUE);
    for (int i = 0; i < 12; i++)
        fill(600 + i, 400, 1, 12, (__tword)i * 700, SCREEN_OPAQUE);
    /* Whole, around (100, 100), and cut to the square, around (200, 100). */
    draw(100, 100);
    w(SCREEN_CLIP), w(200), w(100), w(20), w(20);
    draw(200, 100);
    /* Cut at the corner of the screen: only 10 × 10 of the square. */
    w(SCREEN_CLIP), w(-10), w(-10), w(20), w(20);
    draw(-10, -10);
    /* Outside the screen, and empty: nothing is drawn. */
    w(SCREEN_CLIP), w(1100), w(100), w(20), w(20);
    draw(300, 100);
    w(SCREEN_CLIP), w(300), w(100), w(0), w(20);
    draw(300, 100);
    long words = n;
    printf("clips: %d\n", flush(screen) == words * 3);

    /* The next list starts with the whole screen, and takes many pages. */
    for (int i = 0; i < 400; i++)
        fill(i % 40 * 2, 200 + i / 40 * 2, 1, 1, (__tword)i + 1, SCREEN_OPAQUE);
    words = n;
    printf("long: %d\n", flush(screen) == words * 3);
    for (int i = 0; i < 30; i++) {
        w(SCREEN_IMAGE), w(10), w(10), w(i * 12), w(300), w(SCREEN_OPAQUE);
        trytes(pixels, 100);
    }
    words = n;
    printf("images: %d\n", flush(screen) == words * 3);

    /* The commands before a wrong one have drawn. */
    fill(0, 350, 1, 1, 77, SCREEN_OPAQUE);
    fill(1, 350, 1, 1, 9842, SCREEN_OPAQUE);
    long r = flush(screen);
    printf("bad color: %ld %s\n", r, strerror(errno));
    w(SCREEN_FILL), w(0), w(0), w(1);
    r = flush(screen);
    printf("cut short: %ld %s\n", r, strerror(errno));
    r = write(screen, (char *)list + 1, 3);
    printf("not a word: %ld %s\n", r, strerror(errno));
    r = write(screen, (void *)0x3fffffff3, 3);
    printf("not mapped: %ld %s\n", r, strerror(errno));
    return 0;
}
