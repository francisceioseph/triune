/* termios.c: the line discipline of the console from C (ADR-0047), over
   ioctl with Linux's requests. */
#include <errno.h>
#include <sys/ioctl.h>
#include <termios.h>
#include <unistd.h>

#define TCGETS 0x5401
#define TCSETS 0x5402
#define TCSETSW 0x5403
#define TCSETSF 0x5404
#define TCFLSH 0x540B

int tcgetattr(int fd, struct termios *t) {
    return ioctl(fd, TCGETS, t);
}

int tcsetattr(int fd, int when, const struct termios *t) {
    int request = TCSETS;
    if (when == TCSADRAIN)
        request = TCSETSW;
    else if (when == TCSAFLUSH)
        request = TCSETSF;
    else if (when != TCSANOW) {
        errno = EINVAL;
        return -1;
    }
    return ioctl(fd, request, (void *)t);
}

int tcflush(int fd, int queue) {
    return ioctl(fd, TCFLSH, (void *)(size_t)queue);
}

void cfmakeraw(struct termios *t) {
    t->c_iflag &= ~(BRKINT | ISTRIP | INLCR | IGNCR | ICRNL | IXON);
    t->c_oflag &= ~OPOST;
    t->c_lflag &= ~(ECHO | ECHONL | ICANON | ISIG | IEXTEN);
    t->c_cflag &= ~(CSIZE | PARENB);
    t->c_cflag |= CS8;
    t->c_cc[VMIN] = 1;
    t->c_cc[VTIME] = 0;
}

speed_t cfgetispeed(const struct termios *t) {
    (void)t;
    return B38400;
}

speed_t cfgetospeed(const struct termios *t) {
    (void)t;
    return B38400;
}

int isatty(int fd) {
    struct termios t;
    return tcgetattr(fd, &t) == 0;
}
