/* The line discipline of ADR-0047, checked from C. The console's input
   is typed ahead: "hex", DEL, "llo\n", "secret\n" and Ctrl-D; once the
   program is in raw mode, "ab", Ctrl-C, "c\r"; then nothing more. */
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>

static long millis(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static void show_read(const char *what) {
    char buf[32];
    int n = (int)read(0, buf, sizeof buf);
    printf("%s: %d", what, n);
    for (int i = 0; i < n; i++)
        printf(" %d", buf[i]);
    printf("\n");
}

int main(void) {
    struct termios saved;
    struct termios t;
    printf("tcgetattr: %d\n", tcgetattr(0, &saved));
    printf("flags: %o %o %o %o\n", saved.c_iflag, saved.c_oflag, saved.c_cflag, saved.c_lflag);
    printf("cc: %d %d %d %d %d %d %d\n", saved.c_cc[VINTR], saved.c_cc[VQUIT],
           saved.c_cc[VERASE], saved.c_cc[VKILL], saved.c_cc[VEOF], saved.c_cc[VTIME],
           saved.c_cc[VMIN]);
    int p[2];
    pipe(p);
    printf("isatty: %d %d\n", isatty(0), isatty(p[0]));

    show_read("canonical");

    t = saved;
    t.c_lflag &= ~ECHO;
    tcsetattr(0, TCSANOW, &t);
    show_read("no echo");
    show_read("end of file");

    t = saved;
    cfmakeraw(&t);
    tcsetattr(0, TCSANOW, &t);
    printf("raw mode\n");
    show_read("raw");

    t.c_cc[VMIN] = 0;
    tcsetattr(0, TCSANOW, &t);
    show_read("nothing waiting");

    t.c_cc[VTIME] = 3;
    tcsetattr(0, TCSANOW, &t);
    long before = millis();
    show_read("timed out");
    long waited = millis() - before;
    printf("waited 300 ms: %d\n", waited >= 300 && waited < 400);

    printf("tcflush: %d\n", tcflush(0, TCIFLUSH));
    printf("bad when: %d\n", tcsetattr(0, 7, &t));
    tcsetattr(0, TCSAFLUSH, &saved);
    tcgetattr(0, &t);
    printf("restored: %d\n", memcmp(&t, &saved, sizeof t) == 0);
    return 0;
}
