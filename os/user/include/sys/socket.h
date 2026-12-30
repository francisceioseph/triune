/* <sys/socket.h>: sockets: local streams (ADR-0098), and streams and datagrams of the
   network (ADR-0117). */
#ifndef _SYS_SOCKET_H
#define _SYS_SOCKET_H
#include <sys/types.h>
#include <sys/uio.h>
typedef unsigned int socklen_t;
typedef unsigned short sa_family_t;
#define AF_UNSPEC 0
#define AF_UNIX 1
#define AF_LOCAL AF_UNIX
#define AF_INET 2
#define PF_UNSPEC AF_UNSPEC
#define PF_INET AF_INET
#define PF_UNIX AF_UNIX
#define PF_LOCAL AF_UNIX
#define SOCK_STREAM 1
#define SOCK_DGRAM 2
#define SOCK_SEQPACKET 5
#define SOCK_NONBLOCK 04000
#define SOCK_CLOEXEC 02000000
#define SOMAXCONN 16
#define SHUT_RD 0
#define SHUT_WR 1
#define SHUT_RDWR 2
#define SOL_SOCKET 1
#define SO_REUSEADDR 2
#define SO_TYPE 3
#define SO_ERROR 4
#define SO_KEEPALIVE 9
#define SO_PEERCRED 17
#define SO_ACCEPTCONN 30
#define SCM_RIGHTS 1
#define MSG_PEEK 2
#define MSG_CTRUNC 8
#define MSG_TRUNC 32
#define MSG_DONTWAIT 64
#define MSG_WAITALL 256
#define MSG_NOSIGNAL 16384
#define MSG_CMSG_CLOEXEC 0x40000000
struct sockaddr {
    sa_family_t sa_family;
    char sa_data[14];
};
struct sockaddr_storage {
    sa_family_t ss_family;
    char __data[126];
};
struct msghdr {
    void *msg_name;
    socklen_t msg_namelen;
    struct iovec *msg_iov;
    int msg_iovlen;
    void *msg_control;
    socklen_t msg_controllen;
    int msg_flags;
};
struct cmsghdr {
    socklen_t cmsg_len;
    int cmsg_level;
    int cmsg_type;
};
/* Of the other side, as in Linux: who it was when it connected or listened. */
struct ucred {
    pid_t pid;
    uid_t uid;
    gid_t gid;
};
#define __CMSG_ALIGN(n) (((n) + 3) / 4 * 4)
#define CMSG_LEN(n) (sizeof(struct cmsghdr) + (n))
#define CMSG_SPACE(n) (sizeof(struct cmsghdr) + __CMSG_ALIGN(n))
#define CMSG_DATA(c) ((unsigned char *)((struct cmsghdr *)(c) + 1))
#define CMSG_FIRSTHDR(m) \
    ((m)->msg_controllen >= sizeof(struct cmsghdr) ? (struct cmsghdr *)(m)->msg_control \
                                                   : (struct cmsghdr *)0)
#define CMSG_NXTHDR(m, c) __cmsg_next(m, c)
struct cmsghdr *__cmsg_next(const struct msghdr *m, struct cmsghdr *c);
int socket(int domain, int type, int protocol);
int socketpair(int domain, int type, int protocol, int fds[2]);
int bind(int fd, const struct sockaddr *address, socklen_t n);
int listen(int fd, int backlog);
int accept(int fd, struct sockaddr *address, socklen_t *n);
int accept4(int fd, struct sockaddr *address, socklen_t *n, int flags);
int connect(int fd, const struct sockaddr *address, socklen_t n);
int getsockname(int fd, struct sockaddr *address, socklen_t *n);
int getpeername(int fd, struct sockaddr *address, socklen_t *n);
int getsockopt(int fd, int level, int option, void *value, socklen_t *n);
int setsockopt(int fd, int level, int option, const void *value, socklen_t n);
int shutdown(int fd, int how);
ssize_t send(int fd, const void *buf, size_t n, int flags);
ssize_t recv(int fd, void *buf, size_t n, int flags);
ssize_t sendto(int fd, const void *buf, size_t n, int flags, const struct sockaddr *address,
               socklen_t length);
ssize_t recvfrom(int fd, void *buf, size_t n, int flags, struct sockaddr *address,
                 socklen_t *length);
ssize_t sendmsg(int fd, const struct msghdr *m, int flags);
ssize_t recvmsg(int fd, struct msghdr *m, int flags);
#define SOCK_CLOFORK 0100000000
#define MSG_CMSG_CLOFORK 0x20000000
/* Options of sockets. SO_REUSEADDR to SO_OOBINLINE are kept, and change nothing. The buffers
   have one size, whatever is asked, and the rest cannot be set; there is no urgent data. */
#define SO_DEBUG 1
#define SO_DONTROUTE 5
#define SO_BROADCAST 6
#define SO_SNDBUF 7
#define SO_RCVBUF 8
#define SO_OOBINLINE 10
#define SO_LINGER 13
#define SO_RCVLOWAT 18
#define SO_SNDLOWAT 19
#define SO_RCVTIMEO 20
#define SO_SNDTIMEO 21
#define SO_PROTOCOL 38
#define SO_DOMAIN 39
struct linger {
    int l_onoff;
    int l_linger;
};
#define AF_INET6 10               /* socket has none of it */
#define PF_INET6 AF_INET6
#define MSG_OOB 1
#define MSG_EOR 128
int sockatmark(int fd);
#endif
