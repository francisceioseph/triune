/* clients.c: programs that tell the window server what makes no sense
   (ADR-0099), beside one that does well. It runs under `windows`. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

enum { HELLO = 1, PIXELS, FRAME, NIGHT, OPEN, ABSENT = 19, AWAY = 25, END = 27, HERE };
#define LARGEST 3812798742493

static FILE *out;

static int join(void) {
    struct sockaddr_un a = { .sun_family = AF_UNIX };
    snprintf(a.sun_path, sizeof a.sun_path, "%s/socket", getenv("TRIUNE_SCREEN"));
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (connect(fd, (struct sockaddr *)&a, sizeof a) < 0)
        fprintf(out, "connect: %s\n", strerror(errno));
    return fd;
}

/* Sends n words, each tryte as two octets. Returns -1 if the server left. */
static int send_words(int fd, const __tword *w, int n) {
    const __tryte *t = (const __tryte *)w;
    unsigned char o[6 * 40];
    for (int at = 0; at < 3 * n;) {
        int k = 0;
        for (; k < (int)sizeof o && at < 3 * n; at++) {
            int v = (int)t[at] + 9841;
            o[k++] = v % 243;
            o[k++] = v / 243;
        }
        if (send(fd, o, k, MSG_NOSIGNAL) < 0)
            return -1;
    }
    return 0;
}

static void rest(void) {
    struct timespec t = { .tv_sec = 2 };
    nanosleep(&t, NULL);
}

static const __tword hello[] = { 4, HELLO, 3, 0 };

/* What the server says, until it says kind or leaves. */
static int hears(int fd, __tword kind) {
    for (;;) {
        __tword head[2], word;
        __tryte *t = (__tryte *)head;
        unsigned char o[2];
        for (int i = 0; i < 6; i++) {
            if (recv(fd, o, 2, MSG_WAITALL) != 2)
                return 0;
            t[i] = (__tryte)(o[0] + 243 * o[1] - 9841);
        }
        for (word = 2; word < head[0]; word++)
            for (int i = 0; i < 3; i++)
                if (recv(fd, o, 2, MSG_WAITALL) != 2)
                    return 0;
        if (head[1] == kind)
            return 1;
    }
}

/* One client that says hello and then these words. */
static void tells(const char *what, const __tword *w, int n) {
    int fd = join();
    send_words(fd, hello, 4);
    send_words(fd, w, n);
    /* The server answers this only to one that it still believes. */
    static const __tword ask[] = { 5, OPEN, 1, 'x', 0 };
    send_words(fd, ask, 5);
    fprintf(out, "%s: %s\n", what, hears(fd, ABSENT) ? "believed" : "refused");
    close(fd);
}
#define TELLS(what, ...) \
    do { \
        static const __tword w[] = { __VA_ARGS__ }; \
        tells(what, w, sizeof w / sizeof w[0]); \
    } while (0)

/* A frame of one window at row 100, column 100, of 50 by 50, with the records. */
#define WINDOW(size, words) (size), FRAME, 0, 1, 0, 0, 0, 100, 100, 50, 50, (words)
#define FILL(color) 7 * 9 + 1, 24, 24, 74, 74, (color), 0

/* A client with a window of a color. */
static int shows(__tword color) {
    __tword w[] = { WINDOW(19, 7), FILL(color) };
    w[18] = 27;             /* opaque */
    int fd = join();
    send_words(fd, hello, 4);
    send_words(fd, w, 19);
    return fd;
}

int main(int argc, char **argv) {
    if (getenv("TRIUNE_SCREEN") == NULL) {
        char *again[] = { "windows", "/bin/sh", NULL };
        execv("/bin/windows", again);
        perror("windows");
        return 1;
    }
    out = fopen("/result", "w");

    TELLS("nothing", 2, NIGHT + 100);
    TELLS("a frame without windows", 4, FRAME, 0, 0);
    TELLS("hello again", 4, HELLO, 3, 0);
    TELLS("windows put away, -1 of them", 3, AWAY, -1);
    TELLS("fewer put away than it says", 4, AWAY, 2, 1);
    TELLS("one put away, and more", 6, AWAY, 1, 1, 0, 9);
    TELLS("one put away, without a desk", 5, AWAY, 1, 1, 0);
    TELLS("an end without a name", 3, END, 1);
    TELLS("the end of nobody", 5, END, 1, 1, 'y');
    TELLS("an answer to nothing", 2, HERE);
    TELLS("a reader without a name to read", 1, 32);
    TELLS("a reader of nobody", 4, 32, 1, 'y');
    TELLS("a word to the readers without a text", 2, 33, 1);
    TELLS("a word to the readers, when there are none", 4, 33, 0, 0);
    TELLS("a size of 0", 0, 0);
    TELLS("a size below 0", -5, 0);
    TELLS("a size too large", 1000000000, 0);
    TELLS("a frame of -1 windows", 4, FRAME, 0, -1);
    TELLS("a frame with -1 pictures", 4, FRAME, -1, 0);
    TELLS("a frame that ends early", 6, FRAME, 0, 1, 0, 0);
    TELLS("fewer records than it says", WINDOW(12, 7));
    TELLS("a window far away", 12, FRAME, 0, 1, 0, 0, 0, 100000, 100, 50, 50, 0);
    TELLS("a record of no words", WINDOW(13, 1), 1);
    TELLS("a record below 0", WINDOW(13, 1), -64);
    TELLS("a record longer than the list", WINDOW(13, 1), 7 * 9 + 1);
    TELLS("a color that is none", WINDOW(19, 7), FILL(20000));
    TELLS("a record of no kind", WINDOW(19, 7), 7 * 9 + 8, 0, 0, 9, 9, 0, 0);
    TELLS("a fill outside its window", WINDOW(19, 7), 7 * 9 + 1, -900, -900, 9000, 9000, 0, 0);
    TELLS("a text of more than there is", WINDOW(25, 13),
          13 * 9 + 2, 0, 0, 9, 9, 0, 0, 0, 0, 0, 0, 0, 30);
    TELLS("a mask at 0", WINDOW(25, 13), 13 * 9 + 4, 0, 0, 9, 9, 0, 0, 0, 0, 0, 0, 24, 0);
    TELLS("a mask at the end of all addresses", WINDOW(25, 13),
          13 * 9 + 4, 0, 0, 9, 9, 0, 0, 0, 0, 0, 0, 24, LARGEST - 1);
    TELLS("a picture that it never sent", WINDOW(23, 11),
          11 * 9 + 5, 0, 0, 9, 9, 0, 77, 0, 0, 9, 9);
    TELLS("a picture of 0 by 0", 10, PIXELS, 1, 0, 0, 0, 0, 0, 0, 0);
    TELLS("a picture too large", 10, PIXELS, 1, 4000, 4000, 0, 0, 4000, 4000, (__tword)16000000 * 19683);
    TELLS("part of a picture that is not there", 10, PIXELS, 1, 90, 90, 9, 9, 9, 9, 81 * 19683);
    TELLS("a row past all numbers", 10, PIXELS, 1, 90, 90, LARGEST, 0, 1, 90, 90 * 19683);
    TELLS("fewer runs than pixels", 10, PIXELS, 1, 90, 90, 0, 0, 90, 90, 8099 * 19683);
    TELLS("more runs than pixels", 10, PIXELS, 1, 90, 90, 0, 0, 90, 90, 8101 * 19683);
    TELLS("a run below 0", 11, PIXELS, 1, 90, 90, 0, 0, 90, 90, -5 * 19683, 8105 * 19683);
    TELLS("a picture", 10, PIXELS, 1, 90, 90, 0, 0, 90, 90, 8100 * 19683);

    /* One that speaks before it says hello, one that says half, and one that
       asks and never reads. */
    int fd = join();
    static const __tword early[] = { 4, FRAME, 0, 0 };
    send_words(fd, early, 4);
    fprintf(out, "a frame before hello: %s\n", hears(fd, ABSENT) ? "believed" : "refused");
    close(fd);
    int half = join();
    send_words(half, hello, 2);
    fd = join();
    send_words(fd, hello, 4);
    static const __tword ask[] = { 5, OPEN, 1, 'x', 0 };
    int asked = 0;
    while (asked < 20000 && send_words(fd, ask, 5) == 0)
        asked++;
    fprintf(out, "one that never reads: %s\n", asked < 20000 ? "refused" : "believed");
    close(fd);

    /* More of them than the server takes. */
    int many[16], left = 0;
    for (int i = 0; i < 16; i++) {
        many[i] = join();
        send_words(many[i], hello, 4);
        if (!hears(many[i], 11))
            left++;
    }
    fprintf(out, "of 16 more, refused: %d\n", left);
    for (int i = 0; i < 16; i++)
        close(many[i]);
    close(half);

    /* Two windows; the one in front is of a process that dies. */
    int good = shows(4000);
    rest();
    if (fork() == 0) {
        shows(-4000);
        rest();
        abort();
    }
    sleep(6);
    send_words(good, ask, 5);
    fprintf(out, "at the end: %s\n", hears(good, ABSENT) ? "believed" : "refused");
    fclose(out);
    return 0;
}
