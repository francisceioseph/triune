/* socket.c: sockets (ADR-0098, ADR-0117). The kernel's sendmsg and recvmsg take one buffer
   and an array of descriptors; the structures of POSIX are made here. */
#include <errno.h>
#include <limits.h>
#include <netinet/in.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/uio.h>
#include <sys/un.h>
#include <unistd.h>

typedef __tword word;
word __syscall(word n, word a, word b, word c, word d, word e);

#define NPASS 8                     /* descriptors in one message */

static long ret(word r) {
    if (r < 0) {
        errno = (int)-r;
        return -1;
    }
    return (long)r;
}

static int fail(int e) {
    errno = e;
    return -1;
}

int socket(int domain, int type, int protocol) {
    return (int)ret(__syscall(198, domain, type, protocol, 0, 0));
}

int socketpair(int domain, int type, int protocol, int fds[2]) {
    return (int)ret(__syscall(199, domain, type, protocol, (word)fds, 0));
}

int bind(int fd, const struct sockaddr *address, socklen_t n) {
    return (int)ret(__syscall(200, fd, (word)address, (word)n, 0, 0));
}

int listen(int fd, int backlog) {
    return (int)ret(__syscall(201, fd, backlog, 0, 0, 0));
}

int connect(int fd, const struct sockaddr *address, socklen_t n) {
    return (int)ret(__syscall(203, fd, (word)address, (word)n, 0, 0));
}

/* The name that call number gives, as much as fits in the *n octets at
   address. */
static int name_of(word number, int fd, struct sockaddr *address, socklen_t *n) {
    struct sockaddr_un a;
    char path[sizeof a.sun_path + 1];
    int got = (int)ret(__syscall(number, fd, (word)path, 0, 0, 0));
    if (got < 0)
        return -1;
    if (got > 0) {                  /* of the network */
        memcpy(address, path, (socklen_t)got < *n ? (socklen_t)got : *n);
        *n = (socklen_t)got;
        return 0;
    }
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    size_t length = strlen(path);
    memcpy(a.sun_path, path, length);
    if (length > 0 && length < sizeof a.sun_path)
        length++;                   /* the 0 counts, where there is room */
    length += sizeof a.sun_family;
    memcpy(address, &a, length < *n ? length : *n);
    *n = (socklen_t)length;
    return 0;
}

int getsockname(int fd, struct sockaddr *address, socklen_t *n) {
    return name_of(204, fd, address, n);
}

int getpeername(int fd, struct sockaddr *address, socklen_t *n) {
    return name_of(205, fd, address, n);
}

int accept4(int fd, struct sockaddr *address, socklen_t *n, int flags) {
    int got = (int)ret(__syscall(242, fd, flags, 0, 0, 0));
    if (got >= 0 && address != NULL && getpeername(got, address, n) < 0) {
        int e = errno;
        close(got);
        return fail(e);
    }
    return got;
}

/* Nothing is urgent here, so that no socket is ever at the mark. */
int sockatmark(int fd) {
    struct stat st;
    if (fstat(fd, &st) < 0)
        return -1;
    return S_ISSOCK(st.st_mode) ? 0 : fail(ENOTTY);
}

int accept(int fd, struct sockaddr *address, socklen_t *n) {
    return accept4(fd, address, n, 0);
}

int getsockopt(int fd, int level, int option, void *value, socklen_t *n) {
    int got[3] = { 0, 0, 0 };
    /* It does not linger, and waits without an end. */
    int none = level == SOL_SOCKET && (option == SO_LINGER || option == SO_RCVTIMEO || option == SO_SNDTIMEO);
    if (none) {
        int kind;
        socklen_t size = sizeof kind, all = option == SO_LINGER ? sizeof(struct linger) : sizeof(struct timeval);
        if (getsockopt(fd, SOL_SOCKET, SO_TYPE, &kind, &size) < 0)
            return -1;
        *n = *n < all ? *n : all;
        memset(value, 0, *n);
        return 0;
    }
    if (ret(__syscall(209, fd, level, option, (word)got, 0)) < 0)
        return -1;
    socklen_t size = option == SO_PEERCRED ? sizeof(struct ucred) : sizeof(int);
    if (*n > size)
        *n = size;
    memcpy(value, got, *n);
    return 0;
}

int setsockopt(int fd, int level, int option, const void *value, socklen_t n) {
    int v;
    if (level == SOL_SOCKET && option == SO_LINGER) {
        /* close never waits: what was written goes without the program. */
        struct linger l;
        int domain;
        socklen_t size = sizeof domain;
        if (n < sizeof l)
            return fail(EINVAL);
        memcpy(&l, value, sizeof l);
        if (getsockopt(fd, SOL_SOCKET, SO_DOMAIN, &domain, &size) < 0)
            return -1;
        return l.l_onoff == 0 || domain == AF_UNIX ? 0 : fail(ENOPROTOOPT);
    }
    if (n < sizeof v)
        return fail(EINVAL);
    memcpy(&v, value, sizeof v);
    return (int)ret(__syscall(208, fd, level, option, v, 0));
}

int shutdown(int fd, int how) {
    return (int)ret(__syscall(210, fd, how, 0, 0, 0));
}

struct cmsghdr *__cmsg_next(const struct msghdr *m, struct cmsghdr *c) {
    char *end = (char *)m->msg_control + m->msg_controllen;
    char *next = (char *)c + __CMSG_ALIGN(c->cmsg_len);
    if (c->cmsg_len < sizeof *c || next + sizeof *c > end)
        return NULL;
    return (struct cmsghdr *)next;
}

/* The octets in all of iov, or −1. */
static ssize_t total(const struct iovec *iov, int n) {
    size_t sum = 0;
    if (n < 0 || n > IOV_MAX)
        return fail(EINVAL);
    for (int i = 0; i < n; i++) {
        if (iov[i].iov_len > (size_t)SSIZE_MAX - sum)
            return fail(EINVAL);
        sum += iov[i].iov_len;
    }
    return (ssize_t)sum;
}

static void gather(char *to, const struct iovec *iov, int n) {
    for (int i = 0; i < n; i++) {
        memcpy(to, iov[i].iov_base, iov[i].iov_len);
        to += iov[i].iov_len;
    }
}

static void scatter(const char *from, size_t left, const struct iovec *iov, int n) {
    for (int i = 0; i < n && left > 0; i++) {
        size_t some = left < iov[i].iov_len ? left : iov[i].iov_len;
        memcpy(iov[i].iov_base, from, some);
        from += some;
        left -= some;
    }
}

ssize_t readv(int fd, const struct iovec *iov, int n) {
    ssize_t size = total(iov, n);
    if (size < 0)
        return -1;
    if (n == 1)
        return read(fd, iov->iov_base, iov->iov_len);
    char *buf = malloc((size_t)size + 1);
    if (buf == NULL)
        return -1;
    ssize_t done = read(fd, buf, (size_t)size);
    if (done > 0)
        scatter(buf, (size_t)done, iov, n);
    int e = errno;
    free(buf);
    errno = e;
    return done;
}

ssize_t writev(int fd, const struct iovec *iov, int n) {
    ssize_t size = total(iov, n);
    if (size < 0)
        return -1;
    if (n == 1)
        return write(fd, iov->iov_base, iov->iov_len);
    char *buf = malloc((size_t)size + 1);
    if (buf == NULL)
        return -1;
    gather(buf, iov, n);
    ssize_t done = write(fd, buf, (size_t)size);
    int e = errno;
    free(buf);
    errno = e;
    return done;
}

/* What the kernel takes. */
struct message {
    word data, size, fds, count, flags, name;
};

/* What the kernel takes for the address that a message goes to. */
static int name_in(const struct sockaddr *address, socklen_t n, word *name) {
    *name = address != NULL && n > 0 ? (word)address : 0;
    if (*name != 0 && address->sa_family == AF_INET && n < sizeof(struct sockaddr_in))
        return fail(EINVAL);
    return 0;
}

/* Gives the program the address that a message came from; a stream does not say it
   each time. */
static void name_out(const struct sockaddr_in *from, struct sockaddr *address, socklen_t *n) {
    socklen_t size = from->sin_family == 0 ? 0 : sizeof *from;
    if (address != NULL)
        memcpy(address, from, size < *n ? size : *n);
    *n = size;
}

ssize_t sendmsg(int fd, const struct msghdr *m, int flags) {
    int fds[NPASS];
    int count = 0;
    word name;
    if (name_in(m->msg_name, m->msg_namelen, &name) < 0)
        return -1;
    for (struct cmsghdr *c = CMSG_FIRSTHDR(m); c != NULL; c = CMSG_NXTHDR(m, c)) {
        int n = (int)(c->cmsg_len - sizeof *c) / (int)sizeof(int);
        if (c->cmsg_len < sizeof *c || c->cmsg_level != SOL_SOCKET || c->cmsg_type != SCM_RIGHTS
            || n > NPASS - count)
            return fail(EINVAL);
        memcpy(fds + count, CMSG_DATA(c), (size_t)n * sizeof(int));
        count += n;
    }
    ssize_t size = total(m->msg_iov, m->msg_iovlen);
    if (size < 0)
        return -1;
    char *buf = NULL;
    const void *data = m->msg_iovlen > 0 ? m->msg_iov->iov_base : NULL;
    if (m->msg_iovlen > 1) {
        buf = malloc((size_t)size + 1);
        if (buf == NULL)
            return -1;
        gather(buf, m->msg_iov, m->msg_iovlen);
        data = buf;
    }
    struct message k = { (word)data, (word)size, (word)fds, count, 0, name };
    ssize_t done = ret(__syscall(211, fd, (word)&k, flags, 0, 0));
    int e = errno;
    free(buf);
    errno = e;
    return done;
}

ssize_t recvmsg(int fd, struct msghdr *m, int flags) {
    int fds[NPASS];
    int room = 0;
    if (m->msg_controllen > sizeof(struct cmsghdr))
        room = (int)((m->msg_controllen - sizeof(struct cmsghdr)) / sizeof(int));
    ssize_t size = total(m->msg_iov, m->msg_iovlen);
    if (size < 0)
        return -1;
    char *buf = NULL;
    void *data = m->msg_iovlen > 0 ? m->msg_iov->iov_base : NULL;
    if (m->msg_iovlen > 1) {
        buf = malloc((size_t)size + 1);
        if (buf == NULL)
            return -1;
        data = buf;
    }
    struct sockaddr_in from;
    memset(&from, 0, sizeof from);
    struct message k = { (word)data, (word)size, (word)fds, room < NPASS ? room : NPASS, 0,
                         (word)&from };
    ssize_t done = ret(__syscall(212, fd, (word)&k, flags & ~MSG_WAITALL, 0, 0));
    if (done > 0 && buf != NULL)
        scatter(buf, (size_t)done, m->msg_iov, m->msg_iovlen);
    int e = errno;
    free(buf);
    errno = e;
    if (done < 0)
        return -1;
    int count = (int)k.count;
    m->msg_flags = (int)k.flags;
    name_out(&from, m->msg_name, &m->msg_namelen);
    m->msg_controllen = 0;
    if (count > 0) {
        struct cmsghdr *c = m->msg_control;
        c->cmsg_len = CMSG_LEN((size_t)count * sizeof(int));
        c->cmsg_level = SOL_SOCKET;
        c->cmsg_type = SCM_RIGHTS;
        memcpy(CMSG_DATA(c), fds, (size_t)count * sizeof(int));
        m->msg_controllen = c->cmsg_len;
    }
    return done;
}

ssize_t send(int fd, const void *buf, size_t n, int flags) {
    struct message k = { (word)buf, (word)n, 0, 0, 0, 0 };
    return ret(__syscall(211, fd, (word)&k, flags, 0, 0));
}

ssize_t recv(int fd, void *buf, size_t n, int flags) {
    size_t done = 0;
    for (;;) {
        struct message k = { (word)((char *)buf + done), (word)(n - done), 0, 0, 0, 0 };
        ssize_t r = ret(__syscall(212, fd, (word)&k, flags & ~MSG_WAITALL, 0, 0));
        if (r < 0)
            return done > 0 ? (ssize_t)done : -1;
        done += (size_t)r;
        if (r == 0 || done == n || !(flags & MSG_WAITALL) || (flags & MSG_PEEK))
            return (ssize_t)done;
    }
}

ssize_t sendto(int fd, const void *buf, size_t n, int flags, const struct sockaddr *address,
               socklen_t length) {
    struct message k = { (word)buf, (word)n, 0, 0, 0, 0 };
    if (name_in(address, length, &k.name) < 0)
        return -1;
    return ret(__syscall(211, fd, (word)&k, flags, 0, 0));
}

ssize_t recvfrom(int fd, void *buf, size_t n, int flags, struct sockaddr *address,
                 socklen_t *length) {
    if (address == NULL)
        return recv(fd, buf, n, flags);
    struct sockaddr_in from;
    memset(&from, 0, sizeof from);
    struct message k = { (word)buf, (word)n, 0, 0, 0, (word)&from };
    ssize_t done = ret(__syscall(212, fd, (word)&k, flags & ~MSG_WAITALL, 0, 0));
    if (done >= 0)
        name_out(&from, address, length);
    return done;
}
