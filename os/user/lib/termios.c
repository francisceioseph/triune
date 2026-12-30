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

#define SPEED 017                 /* the bits of c_cflag */

speed_t cfgetispeed(const struct termios *t) {
    return t->c_cflag & SPEED;
}

speed_t cfgetospeed(const struct termios *t) {
    return t->c_cflag & SPEED;
}

int cfsetospeed(struct termios *t, speed_t speed) {
    if (speed > B38400) {
        errno = EINVAL;
        return -1;
    }
    t->c_cflag = (t->c_cflag & ~(tcflag_t)SPEED) | speed;
    return 0;
}

/* B0 is the speed of the other way. */
int cfsetispeed(struct termios *t, speed_t speed) {
    return speed == B0 ? 0 : cfsetospeed(t, speed);
}

int tcdrain(int fd) {
    struct termios t;
    return tcgetattr(fd, &t);
}

int tcsendbreak(int fd, int time) {
    (void)time;
    return tcdrain(fd);
}

int tcgetwinsize(int fd, struct winsize *size) {
    return ioctl(fd, TIOCGWINSZ, size);
}

int tcsetwinsize(int fd, const struct winsize *size) {
    return ioctl(fd, TIOCSWINSZ, (void *)size);
}

int isatty(int fd) {
    struct termios t;
    return tcgetattr(fd, &t) == 0;
}
