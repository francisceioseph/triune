/* <poll.h>: waiting for several files at once (os/interface.md §2,
   ADR-0055, ADR-0090). */
#ifndef _POLL_H
#define _POLL_H
#include <signal.h>
#include <time.h>
#define POLLIN 1
#define POLLPRI 2                 /* never comes: there is no urgent data */
#define POLLOUT 4
#define POLLERR 8
#define POLLHUP 16
#define POLLNVAL 32
#define POLLRDNORM 64
#define POLLRDBAND 128            /* nor this */
#define POLLWRNORM 256
#define POLLWRBAND 512
typedef unsigned long nfds_t;
struct pollfd {
    int fd;
    short events;
    short revents;
};
/* Waits up to timeout milliseconds, or for ever if it is negative. */
int poll(struct pollfd *fds, nfds_t n, int timeout);
/* Waits for a time, or for ever if it is NULL, with mask blocked meanwhile. */
int ppoll(struct pollfd *fds, nfds_t n, const struct timespec *time, const sigset_t *mask);

#endif
