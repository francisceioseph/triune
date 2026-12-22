/* <sys/ioctl.h>: control of the console (os/interface.md §3). */
#ifndef _SYS_IOCTL_H
#define _SYS_IOCTL_H
#define TIOCSCTTY 0x540E
#define TIOCGPGRP 0x540F
#define TIOCSPGRP 0x5410
#define TIOCGWINSZ 0x5413
#define TIOCSWINSZ 0x5414
#define TIOCNOTTY 0x5422
#define TIOCGPTN 0x80045430
#define TIOCGSID 0x5429
struct winsize {
    unsigned short ws_row;
    unsigned short ws_col;
    unsigned short ws_xpixel;
    unsigned short ws_ypixel;
};
/* Takes one argument, a pointer, as every request here needs. */
int ioctl(int fd, unsigned long request, void *arg);
#endif
