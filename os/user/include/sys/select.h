/* <sys/select.h>: waiting for several files at once, as poll does it
   (ADR-0090). */
#ifndef _SYS_SELECT_H
#define _SYS_SELECT_H
#include <signal.h>
#include <sys/time.h>
#include <time.h>
#define FD_SETSIZE 64
typedef struct {
    unsigned int bits[FD_SETSIZE / 32];
} fd_set;
#define FD_SET(fd, set) ((void)((set)->bits[(fd) / 32] |= 1u << ((fd) % 32)))
#define FD_CLR(fd, set) ((void)((set)->bits[(fd) / 32] &= ~(1u << ((fd) % 32))))
#define FD_ISSET(fd, set) ((int)(((set)->bits[(fd) / 32] >> ((fd) % 32)) & 1))
#define FD_ZERO(set) ((void)((set)->bits[0] = 0, (set)->bits[1] = 0))
/* No file has what the third set asks for. */
int select(int n, fd_set *in, fd_set *out, fd_set *other, struct timeval *time);
int pselect(int n, fd_set *in, fd_set *out, fd_set *other, const struct timespec *time,
            const sigset_t *mask);
#endif
