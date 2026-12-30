/* socket.c: the calls about sockets. Those of the network, AF_INET, are in net.c
   and tcp.c (ADR-0117); here are the local ones, AF_UNIX streams (ADR-0098). A
   connection is two
   pipes, one each way, and two sockets that hold their ends. One that listens
   has a queue of those that were made for the programs that connected, until
   accept takes them.

   Descriptors go through a connection beside the octets: they hang on the pipe at
   the octet that they came with. */
#include "net.h"

#define AF_UNSPEC 0
#define AF_UNIX 1
#define AF_INET 2
#define SOCK_STREAM 1
#define SOCK_DGRAM 2
#define NAMEIN 16                 /* octets of a struct sockaddr_in */
#define SOCK_NONBLOCK 2048
#define SOCK_CLOEXEC 524288
#define SOCK_CLOFORK 16777216
#define SHUT_RD 0
#define SHUT_WR 1
#define SHUT_RDWR 2
#define MSG_PEEK 2
#define MSG_CTRUNC 8
#define MSG_TRUNC 32
#define MSG_DONTWAIT 64
#define MSG_NOSIGNAL 16384
#define MSG_CMSG_CLOEXEC 1073741824
#define MSG_CMSG_CLOFORK 536870912
#define SOL_SOCKET 1
#define SOL_TCP 6
#define TCP_NODELAY 1
#define SO_REUSEADDR 2
#define SO_TYPE 3
#define SO_ERROR 4
#define SO_KEEPALIVE 9
#define SO_OOBINLINE 10
#define SO_DEBUG 1
#define SO_DONTROUTE 5
#define SO_BROADCAST 6
#define SO_SNDBUF 7
#define SO_RCVBUF 8
#define SO_RCVLOWAT 18
#define SO_SNDLOWAT 19
#define SO_PROTOCOL 38
#define SO_DOMAIN 39
#define BUFFER 2100               /* octets on their way, at most, in a local stream */
#define INET_BUFFER 8748          /* and in one of the network */
#define SO_PEERCRED 17
#define SO_ACCEPTCONN 30
#define NRIGHTS 32                /* messages with descriptors, on their way */
#define NPASS 8                   /* descriptors in one message */
#define MAXQUEUE 16

struct socket {
    word used;
    struct inet *inet;            /* of the network, which has the rest; or NULL */
    word listening, most, count;  /* the longest queue and this one */
    struct socket *queue, *next;
    struct pipe *in, *out;        /* NULL until it is connected */
    struct inode *ip;             /* the name it is bound to */
    int options;                  /* those that change nothing, one in each bit */
    word pid, uid, gid;           /* of the other side; of itself while it listens */
    char name[SOCKPATH + 1];      /* the address, "" for none */
    char peer[SOCKPATH + 1];
};
static struct socket sockets[NSOCK];

/* Descriptors on their way, at octet `at` of a pipe. */
struct rights {
    struct rights *next;
    word at, count;               /* count is 0 in a free one */
    struct file *files[NPASS];
};
static struct rights rights[NRIGHTS];

static void strcpy_k(char *to, const char *from) {
    while ((*to++ = *from++) != 0)
        ;
}

static struct socket *socket_new(void) {
    for (word i = 0; i < NSOCK; i++) {
        struct socket *s = &sockets[i];
        if (!s->used) {
            memset_t((tryte *)s, 0, sizeof(struct socket));
            s->used = 1;
            return s;
        }
    }
    return NULL;
}

static void rights_free(struct rights *r) {
    for (word i = 0; i < r->count; i++)
        fileclose(r->files[i]);
    r->count = 0;
}

/* The descriptors that nobody will take now. */
static void rights_drop(struct pipe *pi) {
    struct rights **all = pipe_rights(pi);
    while (*all != NULL) {
        struct rights *r = *all;
        *all = r->next;
        rights_free(r);
    }
}

static void disconnect(struct socket *s) {
    if (s->in == NULL)
        return;
    rights_drop(s->in);
    pipeclose(s->in, 0);
    pipeclose(s->out, 1);
    s->in = NULL;
    s->out = NULL;
}

void socket_close(struct socket *s) {
    if (s->inet != NULL) {
        inet_close(s->inet);
        s->inet = NULL;
        s->used = 0;
        return;
    }
    s->listening = 0;
    while (s->queue != NULL) {
        struct socket *t = s->queue;
        s->queue = t->next;
        disconnect(t);
        t->used = 0;
    }
    disconnect(s);
    if (s->ip != NULL)
        iput(s->ip);
    s->used = 0;
    wakeup(&s->most);             /* those who wait to connect */
}

word socket_readable(struct socket *s) {
    if (s->inet != NULL)
        return inet_readable(s->inet);
    return s->listening ? (word)(s->queue != NULL) : s->in == NULL || pipe_readable(s->in);
}

word socket_writable(struct socket *s) {
    if (s->inet != NULL)
        return inet_writable(s->inet);
    return !s->listening && (s->in == NULL || pipe_writable(s->out));
}

/* Whether nothing goes either way, now or later. One that is not connected is
   over too, as in Linux. */
word socket_over(struct socket *s) {
    if (s->inet != NULL)
        return inet_over(s->inet);
    return !s->listening && (s->in == NULL || (pipe_over(s->in) && pipe_over(s->out)));
}

/* Connects a and b. */
static word join(struct socket *a, struct socket *b) {
    a->in = pipenew();
    if (a->in == NULL)
        return -ENOMEM;
    a->out = pipenew();
    if (a->out == NULL) {
        pipeclose(a->in, 0);
        pipeclose(a->in, 1);
        a->in = NULL;
        return -ENOMEM;
    }
    b->in = a->out;
    b->out = a->in;
    return 0;
}

static void credentials(struct socket *s, struct proc *p) {
    s->pid = p->pid;
    s->uid = p->euid;
    s->gid = p->egid;
}

/* A descriptor for s, with the flags of socket and accept4; closes s if there is
   none. */
static word socket_fd(struct socket *s, word flags) {
    struct file *f = filealloc();
    if (f == NULL) {
        socket_close(s);
        return -ENFILE;
    }
    f->type = FD_SOCKET;
    f->socket = s;
    f->readable = 1;
    f->writable = 1;
    f->nonblock = (word)(((int)flags & SOCK_NONBLOCK) != 0);
    word fd = fdalloc(f);
    if (fd < 0)
        fileclose(f);
    else
        myproc()->cloexec[fd] = closing((int)flags);
    return fd;
}

/* Whether the arguments of socket and socketpair are of a local stream: 0, or
   −errno. */
static word is_known(void) {
    if (arg(0) != AF_UNIX)
        return -EAFNOSUPPORT;
    int type = (int)arg(1) & ~(SOCK_NONBLOCK | SOCK_CLOEXEC | SOCK_CLOFORK);
    if (type != SOCK_STREAM)
        return -ESOCKTNOSUPPORT;
    return arg(2) == 0 ? 0 : -EPROTONOSUPPORT;
}

static word inet_new_socket(void) {
    word type = (word)((int)arg(1) & ~(SOCK_NONBLOCK | SOCK_CLOEXEC | SOCK_CLOFORK));
    if (type != SOCK_STREAM && type != SOCK_DGRAM)
        return -ESOCKTNOSUPPORT;
    struct socket *s = socket_new();
    if (s == NULL)
        return -ENFILE;
    word err;
    s->inet = inet_socket(type, arg(2), s, &err);
    if (s->inet != NULL)
        return socket_fd(s, arg(1));
    s->used = 0;
    return err;
}

/* socket(domain, type, protocol) */
word sys_socket(void) {
    if (arg(0) == AF_INET)
        return inet_new_socket();
    word r = is_known();
    if (r < 0)
        return r;
    struct socket *s = socket_new();
    return s == NULL ? -ENFILE : socket_fd(s, arg(1));
}

/* socketpair(domain, type, protocol, fds) */
word sys_socketpair(void) {
    if (arg(0) == AF_INET)
        return -EOPNOTSUPP;
    word r = is_known();
    if (r < 0)
        return r;
    struct socket *a = socket_new();
    struct socket *b = a == NULL ? NULL : socket_new();
    r = b == NULL ? -ENFILE : join(a, b);
    if (r < 0) {
        if (a != NULL)
            a->used = 0;
        if (b != NULL)
            b->used = 0;
        return r;
    }
    struct proc *p = myproc();
    credentials(a, p);
    credentials(b, p);
    word fd0 = socket_fd(a, arg(1));
    word fd1 = fd0 < 0 ? fd0 : socket_fd(b, arg(1));
    if (fd0 < 0)
        socket_close(b);
    tryte out[8];
    set_octets(out, fd0, 4);
    set_octets(out + 4, fd1, 4);
    if (fd1 >= 0 && copyout(p->space, arg(3), out, 8) < 0) {
        fileclose(p->ofile[fd1]);
        p->ofile[fd1] = NULL;
        fd1 = -EFAULT;
    }
    if (fd0 >= 0 && fd1 < 0) {
        fileclose(p->ofile[fd0]);
        p->ofile[fd0] = NULL;
    }
    return fd1 < 0 ? fd1 : 0;
}

/* The socket of descriptor arg 0, or NULL and −errno in *err. */
static struct socket *argsocket(struct file **pf, word *err) {
    struct file *f = argfd(0, NULL);
    *pf = f;
    *err = f == NULL ? -EBADF : -ENOTSOCK;
    return f == NULL || f->type != FD_SOCKET ? NULL : f->socket;
}

/* Copies the path in the struct sockaddr_un at arg 1, of arg 2 octets. */
static word argname(char *name) {
    word n = arg(2);
    tryte family[2];
    if (n < 2 || n > SOCKPATH + 2)
        return -EINVAL;
    if (copyin(myproc()->space, family, arg(1), 2) < 0)
        return -EFAULT;
    if (family[0] != AF_UNIX || family[1] != 0)
        return -EAFNOSUPPORT;
    n = n - 2;
    tryte octets[SOCKPATH];
    if (copyin(myproc()->space, octets, arg(1) + 2, n) < 0)
        return -EFAULT;
    word k = 0;
    while (k < n && octets[k] != 0) {
        if (octets[k] < 0 || octets[k] > 255)
            return -EINVAL;
        name[k] = (char)(int)octets[k];
        k++;
    }
    name[k] = 0;
    return k == 0 ? -EINVAL : 0;  /* there are no names outside the files */
}

/* The struct sockaddr_in at user address at, of n octets: 0, or −errno. */
static word get_inet(word at, word n, word *host, word *port) {
    tryte a[NAMEIN];
    if (n < NAMEIN)
        return -EINVAL;
    if (copyin(myproc()->space, a, at, NAMEIN) < 0)
        return -EFAULT;
    for (word i = 0; i < 8; i++) {
        if (a[i] < 0 || a[i] > 255)
            return -EINVAL;
    }
    if (a[0] != AF_INET || a[1] != 0)
        return -EAFNOSUPPORT;
    *port = get16(a + 2);
    *host = get32(a + 4);
    return 0;
}

static word put_inet(word at, word host, word port) {
    tryte a[NAMEIN];
    memset_t(a, 0, NAMEIN);
    a[0] = AF_INET;
    put16(a + 2, port);
    put32(a + 4, host);
    return copyout(myproc()->space, at, a, NAMEIN) < 0 ? -EFAULT : 0;
}

/* bind(fd, address, length): makes a file of type socket, which connect finds. */
word sys_bind(void) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
    if (s->inet != NULL) {
        word host, port;
        err = get_inet(arg(1), arg(2), &host, &port);
        return err < 0 ? err : inet_bind(s->inet, host, port);
    }
    char name[SOCKPATH + 1];
    err = argname(name);
    if (err < 0)
        return err;
    if (s->ip != NULL || s->in != NULL)
        return -EINVAL;
    s->ip = make_socket(name, &err);
    if (s->ip == NULL)
        return err == -EEXIST ? -EADDRINUSE : err;
    strcpy_k(s->name, name);
    return 0;
}

/* listen(fd, backlog) */
word sys_listen(void) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
    word most = arg(1) < 1 ? 1 : arg(1) > MAXQUEUE ? MAXQUEUE : arg(1);
    if (s->inet != NULL)
        return inet_listen(s->inet, most);
    if (s->in != NULL)
        return -EINVAL;
    if (s->ip == NULL)
        return -EDESTADDRREQ;
    s->most = most;
    s->listening = 1;
    credentials(s, myproc());
    return 0;
}

static struct socket *listener(struct inode *ip) {
    for (word i = 0; i < NSOCK; i++) {
        if (sockets[i].used && sockets[i].listening && sockets[i].ip == ip)
            return &sockets[i];
    }
    return NULL;
}

/* connect(fd, address, length): waits only while the queue is full. */
word sys_connect(void) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
    if (s->inet != NULL) {
        word host, port;
        tryte family[2];
        if (arg(2) >= 2 && copyin(myproc()->space, family, arg(1), 2) == 0 && family[0] == AF_UNSPEC
            && family[1] == 0)
            return inet_disconnect(s->inet);
        err = get_inet(arg(1), arg(2), &host, &port);
        return err < 0 ? err : inet_connect(s->inet, host, port, f->nonblock);
    }
    char name[SOCKPATH + 1];
    err = argname(name);
    if (err < 0)
        return err;
    if (s->in != NULL)
        return -EISCONN;
    if (s->listening)
        return -EOPNOTSUPP;
    struct inode *ip = namei(NULL, name, 1, &err);
    if (ip == NULL)
        return err;
    err = ip->type != T_SOCKET ? -ECONNREFUSED : allowed(ip, MAY_WRITE);
    struct proc *p = myproc();
    struct socket *l = NULL;
    while (err == 0) {
        l = listener(ip);
        if (l == NULL)
            err = -ECONNREFUSED;
        else if (l->count < l->most)
            break;
        else if (f->nonblock)
            err = -EAGAIN;
        else if (interrupted())
            err = -ERESTART;
        else
            sleep(&l->most);
        if (s->in != NULL)        /* someone who shares s was first */
            err = -EISCONN;
    }
    iput(ip);
    if (err < 0)
        return err;
    struct socket *t = socket_new();
    if (t == NULL)
        return -ENFILE;
    err = join(s, t);
    if (err < 0) {
        t->used = 0;
        return err;
    }
    credentials(t, p);
    s->pid = l->pid;
    s->uid = l->uid;
    s->gid = l->gid;
    strcpy_k(s->peer, l->name);
    strcpy_k(t->name, l->name);
    strcpy_k(t->peer, s->name);
    struct socket **last = &l->queue;
    while (*last != NULL)
        last = &(*last)->next;
    *last = t;
    l->count++;
    wakeup(&l->queue);
    pollwake();
    return 0;
}

/* Whether the program has room for one descriptor more: 0, or −errno. */
static word has_room(void) {
    word fd = fdfree();
    if (fd < 0)
        return fd;
    struct file *room = filealloc();
    if (room == NULL)
        return -ENFILE;
    fileclose(room);
    return 0;
}

static word inet_accept(struct inet *l, word nonblock, word flags) {
    if (l->protocol != P_TCP)
        return -EOPNOTSUPP;
    if (l->state != LISTEN)
        return -EINVAL;
    while (l->queue == NULL) {
        if (nonblock)
            return -EAGAIN;
        if (interrupted())
            return -ERESTART;
        sleep(l);
    }
    word err = has_room();
    if (err < 0)
        return err;
    struct socket *s = socket_new();
    if (s == NULL)
        return -ENFILE;
    s->inet = tcp_accept(l);
    s->inet->socket = s;
    return socket_fd(s, flags);
}

/* accept4(fd, flags): a descriptor for the first in the queue. */
word sys_accept4(void) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
    if (((int)arg(1) & ~(SOCK_NONBLOCK | SOCK_CLOEXEC | SOCK_CLOFORK)) != 0)
        return -EINVAL;
    if (s->inet != NULL)
        return inet_accept(s->inet, f->nonblock, arg(1));
    if (!s->listening)
        return -EINVAL;
    while (s->queue == NULL) {
        if (f->nonblock)
            return -EAGAIN;
        if (interrupted())
            return -ERESTART;
        sleep(&s->queue);
    }
    struct socket *t = s->queue;
    /* A program with no room for it leaves it in the queue. */
    err = has_room();
    if (err < 0)
        return err;
    s->queue = t->next;
    t->next = NULL;
    s->count--;
    wakeup(&s->most);
    return socket_fd(t, arg(1));
}

/* getsockname(fd, buffer) and getpeername(fd, buffer): the path, with the 0 at
   its end, in the SOCKPATH + 1 octets at buffer, and 0; or for the network a struct
   sockaddr_in, and its size. */
static word name_of(word peer) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
    if (s->inet != NULL) {
        struct inet *c = s->inet;
        if (peer && c->peerport == 0)
            return -ENOTCONN;
        err = put_inet(arg(1), peer ? c->peer : c->host, peer ? c->peerport : c->port);
        return err < 0 ? err : NAMEIN;
    }
    if (peer && s->in == NULL)
        return -ENOTCONN;
    char *name = peer ? s->peer : s->name;
    tryte out[SOCKPATH + 1];
    word n = 0;
    do {
        out[n] = (tryte)(int)name[n];
        n++;
    } while (name[n - 1] != 0);
    return copyout(myproc()->space, arg(1), out, n) < 0 ? -EFAULT : 0;
}

word sys_getsockname(void) {
    return name_of(0);
}

word sys_getpeername(void) {
    return name_of(1);
}

/* The options that a program may set and that change nothing here: their bit, or 0. */
static int bit_of(word option) {
    return option == SO_DEBUG || option == SO_REUSEADDR || option == SO_DONTROUTE
                   || option == SO_BROADCAST || option == SO_KEEPALIVE || option == SO_OOBINLINE
               ? 1 << (int)option
               : 0;
}

/* getsockopt(fd, level, option, buffer): one int, or three for SO_PEERCRED: the
   process, the user and the group of the other side. */
word sys_getsockopt(void) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
    struct inet *c = s->inet;
    word n = 4;
    tryte out[12];
    if (c != NULL && c->protocol == P_TCP && arg(1) == SOL_TCP && arg(2) == TCP_NODELAY)
        set_octets(out, c->prompt, 4);
    else if (arg(1) != SOL_SOCKET)
        return -ENOPROTOOPT;
    else if (arg(2) == SO_TYPE)
        set_octets(out, c != NULL && c->protocol != P_TCP ? (word)SOCK_DGRAM : (word)SOCK_STREAM, 4);
    else if (arg(2) == SO_ERROR) {
        set_octets(out, c != NULL ? -c->error : 0, 4);
        if (c != NULL)
            c->error = 0;
    } else if (arg(2) == SO_ACCEPTCONN)
        set_octets(out, c != NULL ? (word)(c->state == LISTEN) : s->listening, 4);
    else if (arg(2) == SO_PEERCRED && c == NULL) {
        if (s->in == NULL)
            return -ENOTCONN;
        set_octets(out, s->pid, 4);
        set_octets(out + 4, s->uid, 4);
        set_octets(out + 8, s->gid, 4);
        n = 12;
    } else if (bit_of(arg(2)) != 0)
        set_octets(out, (word)((s->options & bit_of(arg(2))) != 0), 4);
    else if (arg(2) == SO_SNDBUF || arg(2) == SO_RCVBUF)
        set_octets(out, c != NULL ? (word)INET_BUFFER : (word)BUFFER, 4);
    else if (arg(2) == SO_RCVLOWAT || arg(2) == SO_SNDLOWAT)
        set_octets(out, 1, 4);
    else if (arg(2) == SO_DOMAIN)
        set_octets(out, c != NULL ? (word)AF_INET : (word)AF_UNIX, 4);
    else if (arg(2) == SO_PROTOCOL)
        set_octets(out, c != NULL ? c->protocol : 0, 4);
    else
        return -ENOPROTOOPT;
    return copyout(myproc()->space, arg(3), out, n) < 0 ? -EFAULT : 0;
}

/* setsockopt(fd, level, option, value): of the options of all sockets, those that change
   nothing here; and TCP_NODELAY. */
word sys_setsockopt(void) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
    struct inet *c = s->inet;
    /* A program asks for buffers of a size, and gets those that there are. */
    if (arg(1) == SOL_SOCKET && (arg(2) == SO_SNDBUF || arg(2) == SO_RCVBUF))
        return arg(3) <= 0 ? -EINVAL : 0;
    if (arg(1) == SOL_SOCKET && bit_of(arg(2)) != 0) {
        s->options = arg(3) != 0 ? s->options | bit_of(arg(2)) : s->options & ~bit_of(arg(2));
        return 0;
    }
    if (c == NULL || c->protocol != P_TCP || arg(1) != SOL_TCP || arg(2) != TCP_NODELAY)
        return -ENOPROTOOPT;
    c->prompt = (word)(arg(3) != 0);
    tcp_output(c, 0);
    net_run();
    return 0;
}

/* shutdown(fd, how) */
word sys_shutdown(void) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
    if (arg(1) < SHUT_RD || arg(1) > SHUT_RDWR)
        return -EINVAL;
    if (s->inet != NULL)
        return inet_shutdown(s->inet, (word)(arg(1) != SHUT_WR), (word)(arg(1) != SHUT_RD));
    if (s->in == NULL)
        return -ENOTCONN;
    if (arg(1) != SHUT_WR) {
        rights_drop(s->in);
        pipeshut(s->in, 0);
    }
    if (arg(1) != SHUT_RD)
        pipeshut(s->out, 1);
    return 0;
}

/* Sends n octets from src, with the descriptors of r, or none if it is NULL. */
static word send(struct socket *s, word src, word n, struct rights *r, word nonblock, word quiet) {
    if (s->in == NULL)
        return -ENOTCONN;
    struct pipe *pi = s->out;
    if (r == NULL)
        return pipewrite(pi, src, n, nonblock, quiet);
    /* The first octets go in without a wait between: they are at `at`. */
    word err = pipe_room(pi, n, nonblock);
    if (err < 0)
        return err;
    struct rights **last = pipe_rights(pi);
    while (*last != NULL)
        last = &(*last)->next;
    r->at = pipe_end(pi);
    r->next = NULL;
    *last = r;
    err = pipewrite(pi, src, n, nonblock, quiet);
    if (err < 0)
        *last = NULL;             /* nothing went in, and no one has seen it */
    return err;
}

word socket_send(struct socket *s, word src, word n, word nonblock) {
    if (s->inet != NULL)
        return inet_send(s->inet, src, n, 0, 0, nonblock, 0);
    return send(s, src, n, NULL, nonblock, 0);
}

/* Receives at most n octets, those of one message with descriptors at most. If
   some came with the first, *got is them, out of the pipe. */
static word receive(struct socket *s, word dst, word n, word nonblock, word peek,
                    struct rights **got) {
    *got = NULL;
    if (s->in == NULL)
        return -ENOTCONN;
    if (n == 0)
        return 0;
    struct pipe *pi = s->in;
    word err = pipe_wait(pi, nonblock);
    if (err <= 0)
        return err;
    word start = pipe_start(pi);
    struct rights **all = pipe_rights(pi);
    struct rights *first = *all != NULL && (*all)->at == start ? *all : NULL;
    struct rights *next = first != NULL ? first->next : *all;
    if (next != NULL && n > next->at - start)
        n = next->at - start;
    err = piperead(pi, dst, n, 1);
    if (err > 0 && peek)
        pipe_unread(pi, start);
    else if (err > 0 && first != NULL) {
        *all = next;
        *got = first;
    }
    return err;
}

/* A plain read: descriptors on the way are closed. */
word socket_receive(struct socket *s, word dst, word n, word nonblock) {
    if (s->inet != NULL) {
        word host, port, cut;
        return inet_receive(s->inet, dst, n, nonblock, 0, &host, &port, &cut);
    }
    struct rights *r;
    word done = receive(s, dst, n, nonblock, 0, &r);
    if (r != NULL)
        rights_free(r);
    return done;
}

/* What sendmsg and recvmsg take: six words. */
struct message {
    word data, size;
    word fds, count;              /* an array of int, and how many it has or has room for */
    word flags;                   /* what recvmsg found */
    word name;                    /* a struct sockaddr_in: where to, or room for where
                                     from; or 0 */
};

/* The rights that a message sends. */
static struct rights *collect(struct message *m, word *err) {
    struct proc *p = myproc();
    tryte fds[4 * NPASS];
    if (m->count < 0 || m->count > NPASS || m->size < 1) {
        *err = -EINVAL;
        return NULL;
    }
    if (copyin(p->space, fds, m->fds, 4 * m->count) < 0) {
        *err = -EFAULT;
        return NULL;
    }
    struct rights *r = NULL;
    for (word i = 0; i < NRIGHTS && r == NULL; i++) {
        if (rights[i].count == 0)
            r = &rights[i];
    }
    if (r == NULL) {
        *err = -ETOOMANYREFS;
        return NULL;
    }
    for (word i = 0; i < m->count; i++) {
        word fd = octets_value(fds + 4 * i, 4);
        struct file *f = fd < 0 || fd >= NOFILE ? NULL : p->ofile[fd];
        if (f == NULL || f->type == FD_SOCKET) {
            rights_free(r);
            /* A socket on its way through itself would never be closed. */
            *err = f == NULL ? -EBADF : -EINVAL;
            return NULL;
        }
        r->files[i] = filedup(f);
        r->count = i + 1;
    }
    return r;
}

/* sendmsg(fd, message, flags) */
word sys_sendmsg(void) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
    int flags = (int)arg(2);
    if (flags & ~(MSG_DONTWAIT | MSG_NOSIGNAL))
        return -EOPNOTSUPP;
    struct message m;
    if (copyin(myproc()->space, (tryte *)&m, arg(1), sizeof(struct message)) < 0)
        return -EFAULT;
    if (m.size < 0)
        return -EINVAL;
    word nonblock = (word)(f->nonblock || (flags & MSG_DONTWAIT));
    word quiet = (word)((flags & MSG_NOSIGNAL) != 0);
    if (s->inet != NULL) {
        word host = 0, port = 0;
        if (m.count != 0)
            return -EINVAL;
        if (m.name != 0) {
            if (s->inet->protocol == P_TCP)
                return -EISCONN;
            err = get_inet(m.name, NAMEIN, &host, &port);
            if (err < 0)
                return err;
            if (port == 0 && s->inet->protocol == P_UDP)
                return -EINVAL;
            if (host == 0)
                host = LOOPBACK;
        }
        return inet_send(s->inet, m.data, m.size, host, port, nonblock, quiet);
    }
    if (m.name != 0)
        return -EISCONN;
    struct rights *r = NULL;
    if (m.count != 0) {
        r = collect(&m, &err);
        if (r == NULL)
            return err;
    }
    word done = send(s, m.data, m.size, r, nonblock, quiet);
    if (done < 0 && r != NULL)
        rights_free(r);
    return done;
}

/* recvmsg(fd, message, flags): the message says how many descriptors came, and
   whether some were lost for want of room. */
word sys_recvmsg(void) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
    int flags = (int)arg(2);
    if (flags & ~(MSG_DONTWAIT | MSG_PEEK | MSG_CMSG_CLOEXEC | MSG_CMSG_CLOFORK))
        return -EOPNOTSUPP;
    struct proc *p = myproc();
    struct message m;
    if (copyin(p->space, (tryte *)&m, arg(1), sizeof(struct message)) < 0)
        return -EFAULT;
    if (m.size < 0 || m.count < 0)
        return -EINVAL;
    struct rights *r = NULL;
    word nonblock = (word)(f->nonblock || (flags & MSG_DONTWAIT));
    word peek = (word)((flags & MSG_PEEK) != 0);
    word done, cut = 0;
    if (s->inet != NULL) {
        word host, port;
        done = inet_receive(s->inet, m.data, m.size, nonblock, peek, &host, &port, &cut);
        if (done >= 0 && m.name != 0 && s->inet->protocol != P_TCP
            && put_inet(m.name, host, port) < 0)
            return -EFAULT;
    } else {
        done = receive(s, m.data, m.size, nonblock, peek, &r);
    }
    if (done < 0)
        return done;
    word room = m.count;
    m.count = 0;
    m.flags = cut > 0 ? (word)MSG_TRUNC : (word)0;
    if (r != NULL) {
        tryte fds[4 * NPASS];
        for (word i = 0; i < r->count && i < room; i++) {
            word fd = fdalloc(r->files[i]);
            if (fd < 0)
                break;
            filedup(r->files[i]);
            p->cloexec[fd] = (char)((flags & MSG_CMSG_CLOEXEC ? 1 : 0) + (flags & MSG_CMSG_CLOFORK ? 2 : 0));
            set_octets(fds + 4 * i, fd, 4);
            m.count = i + 1;
        }
        if (m.count < r->count)
            m.flags = MSG_CTRUNC;
        rights_free(r);
        if (copyout(p->space, m.fds, fds, 4 * m.count) < 0)
            return -EFAULT;
    }
    if (copyout(p->space, arg(1), (tryte *)&m, sizeof(struct message)) < 0)
        return -EFAULT;
    return done;
}
