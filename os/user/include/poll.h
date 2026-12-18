/* <poll.h>: waiting for several files at once (os/interface.md §2,
   ADR-0055). */
#ifndef _POLL_H
#define _POLL_H
#define POLLIN 1
#define POLLOUT 4
#define POLLNVAL 32
typedef unsigned long nfds_t;
struct pollfd {
    int fd;
    short events;
    short revents;
};
/* Waits up to timeout milliseconds, or for ever if it is negative. */
int poll(struct pollfd *fds, nfds_t n, int timeout);
#endif
