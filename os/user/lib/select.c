/* select.c: select and pselect, over ppoll (ADR-0090). */
#include <errno.h>
#include <poll.h>
#include <stddef.h>
#include <sys/select.h>

static int asks(int fd, const fd_set *set) {
    return set != NULL && FD_ISSET(fd, set);
}

/* Leaves in set those of the n descriptors at fds that it has and that are
   ready for one of events; returns how many. */
static int keep(const struct pollfd *fds, int n, fd_set *set, int events) {
    int count = 0;
    for (int i = 0; i < n && set != NULL; i++) {
        if (!FD_ISSET(i, set))
            continue;
        if (fds[i].revents & events)
            count++;
        else
            FD_CLR(i, set);
    }
    return count;
}

int pselect(int n, fd_set *in, fd_set *out, fd_set *other, const struct timespec *time,
            const sigset_t *mask) {
    if (n < 0 || n > FD_SETSIZE) {
        errno = EINVAL;
        return -1;
    }
    struct pollfd fds[FD_SETSIZE];
    for (int i = 0; i < n; i++) {
        int events = (asks(i, in) ? POLLIN : 0) | (asks(i, out) ? POLLOUT : 0);
        fds[i].fd = events != 0 || asks(i, other) ? i : -1;
        fds[i].events = (short)events;
        fds[i].revents = 0;
    }
    if (ppoll(fds, (nfds_t)n, time, mask) < 0)
        return -1;
    for (int i = 0; i < n; i++) {
        if (fds[i].revents & POLLNVAL) {
            errno = EBADF;
            return -1;
        }
    }
    return keep(fds, n, in, POLLIN | POLLHUP | POLLERR) + keep(fds, n, out, POLLOUT | POLLERR)
        + keep(fds, n, other, 0);
}

int select(int n, fd_set *in, fd_set *out, fd_set *other, struct timeval *time) {
    struct timespec ts;
    if (time != NULL) {
        if (time->tv_usec < 0 || time->tv_usec > 999999) {
            errno = EINVAL;
            return -1;
        }
        ts.tv_sec = time->tv_sec;
        ts.tv_nsec = time->tv_usec * 1000;
    }
    return pselect(n, in, out, other, time != NULL ? &ts : NULL, NULL);
}
