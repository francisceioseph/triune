/* The console's window size and SIGWINCH of ADR-0046, checked from C.
   The host's terminal starts at 30 rows by 100 columns, and changes to 40
   by 120 once the program has written "ready". */
#include <signal.h>
#include <stdio.h>
#include <sys/ioctl.h>
#include <unistd.h>

static volatile int winches;

static void on_winch(int s) {
    (void)s;
    winches++;
}

static void show(const char *what) {
    struct winsize ws;
    int r = ioctl(0, TIOCGWINSZ, &ws);
    printf("%s: %d %dx%d %d %d, %d SIGWINCH\n", what, r, ws.ws_row, ws.ws_col, ws.ws_xpixel,
           ws.ws_ypixel, winches);
}

int main(void) {
    setpgid(0, 0);
    tcsetpgrp(0, getpid());
    signal(SIGWINCH, on_winch);
    show("host");
    struct winsize small = {10, 40, 0, 0};
    printf("set: %d\n", ioctl(0, TIOCSWINSZ, &small));
    show("set");
    printf("set again: %d\n", ioctl(0, TIOCSWINSZ, &small));
    show("same");
    printf("ready\n");
    fflush(stdout);
    while (winches < 2)
        pause();
    show("resized");
    signal(SIGWINCH, SIG_DFL);
    printf("bad request: %d\n", ioctl(0, 1, &small));
    return 0;
}
