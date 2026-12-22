/* socket.c: local sockets, AF_UNIX streams (ADR-0098). A connection is two
   pipes, one each way, and two sockets that hold their ends. One that listens
   has a queue of those that were made for the programs that connected, until
   accept takes them.

   Descriptors go through a connection beside the octets: they hang on the pipe at
   the octet that they came with. */
#include "kernel.h"

#define AF_UNIX 1
#define SOCK_STREAM 1
#define SOCK_NONBLOCK 2048
#define SOCK_CLOEXEC 524288
#define SHUT_RD 0
#define SHUT_WR 1
#define SHUT_RDWR 2
#define MSG_PEEK 2
#define MSG_CTRUNC 8
#define MSG_DONTWAIT 64
#define MSG_NOSIGNAL 16384
#define MSG_CMSG_CLOEXEC 1073741824
#define SOL_SOCKET 1
#define SO_TYPE 3
#define SO_ERROR 4
#define SO_PEERCRED 17
#define SO_ACCEPTCONN 30
#define NRIGHTS 32                /* messages with descriptors, on their way */
#define NPASS 8                   /* descriptors in one message */
#define MAXQUEUE 16

struct socket {
    word used;
    word listening, most, count;  /* the longest queue and this one */
    struct socket *queue, *next;
    struct pipe *in, *out;        /* NULL until it is connected */
    struct inode *ip;             /* the name it is bound to */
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
    return s->listening ? (word)(s->queue != NULL) : s->in == NULL || pipe_readable(s->in);
}

word socket_writable(struct socket *s) {
    return !s->listening && (s->in == NULL || pipe_writable(s->out));
}

/* Whether nothing goes either way, now or later. One that is not connected is
   over too, as in Linux. */
word socket_over(struct socket *s) {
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
        myproc()->cloexec[fd] = (char)(((int)flags & SOCK_CLOEXEC) != 0);
    return fd;
}

/* Whether the arguments of socket and socketpair are of a local stream: 0, or
   −errno. */
static word is_known(void) {
    if (arg(0) != AF_UNIX)
        return -EAFNOSUPPORT;
    int type = (int)arg(1) & ~(SOCK_NONBLOCK | SOCK_CLOEXEC);
    if (type != SOCK_STREAM)
        return -ESOCKTNOSUPPORT;
    return arg(2) == 0 ? 0 : -EPROTONOSUPPORT;
}

/* socket(domain, type, protocol) */
word sys_socket(void) {
    word r = is_known();
    if (r < 0)
        return r;
    struct socket *s = socket_new();
    return s == NULL ? -ENFILE : socket_fd(s, arg(1));
}

/* socketpair(domain, type, protocol, fds) */
word sys_socketpair(void) {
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

/* bind(fd, address, length): makes a file of type socket, which connect finds. */
word sys_bind(void) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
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
    if (s->ip == NULL || s->in != NULL)
        return -EINVAL;
    s->most = arg(1) < 1 ? 1 : arg(1) > MAXQUEUE ? MAXQUEUE : arg(1);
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
    char name[SOCKPATH + 1];
    err = argname(name);
    if (err < 0)
        return err;
    if (s->in != NULL)
        return -EISCONN;
    if (s->listening)
        return -EINVAL;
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
        else if (interrupted(p))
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

/* accept4(fd, flags): a descriptor for the first in the queue. */
word sys_accept4(void) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
    if (((int)arg(1) & ~(SOCK_NONBLOCK | SOCK_CLOEXEC)) != 0 || !s->listening)
        return -EINVAL;
    while (s->queue == NULL) {
        if (f->nonblock)
            return -EAGAIN;
        if (interrupted(myproc()))
            return -ERESTART;
        sleep(&s->queue);
    }
    struct socket *t = s->queue;
    /* A program with no room for it leaves it in the queue. */
    word fd = fdfree();
    if (fd < 0)
        return fd;
    struct file *room = filealloc();
    if (room == NULL)
        return -ENFILE;
    fileclose(room);
    s->queue = t->next;
    t->next = NULL;
    s->count--;
    wakeup(&s->most);
    return socket_fd(t, arg(1));
}

/* getsockname(fd, buffer) and getpeername(fd, buffer): the path, with the 0 at
   its end, in the SOCKPATH + 1 octets at buffer. */
static word name_of(word peer) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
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

/* getsockopt(fd, level, option, buffer): one int, or three for SO_PEERCRED: the
   process, the user and the group of the other side. */
word sys_getsockopt(void) {
    struct file *f;
    word err;
    struct socket *s = argsocket(&f, &err);
    if (s == NULL)
        return err;
    if (arg(1) != SOL_SOCKET)
        return -ENOPROTOOPT;
    word n = 4;
    tryte out[12];
    if (arg(2) == SO_TYPE)
        set_octets(out, SOCK_STREAM, 4);
    else if (arg(2) == SO_ERROR)
        set_octets(out, 0, 4);
    else if (arg(2) == SO_ACCEPTCONN)
        set_octets(out, s->listening, 4);
    else if (arg(2) == SO_PEERCRED) {
        if (s->in == NULL)
            return -ENOTCONN;
        set_octets(out, s->pid, 4);
        set_octets(out + 4, s->uid, 4);
        set_octets(out + 8, s->gid, 4);
        n = 12;
    } else
        return -ENOPROTOOPT;
    return copyout(myproc()->space, arg(3), out, n) < 0 ? -EFAULT : 0;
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
    struct rights *r;
    word done = receive(s, dst, n, nonblock, 0, &r);
    if (r != NULL)
        rights_free(r);
    return done;
}

/* What sendmsg and recvmsg take: five words. */
struct message {
    word data, size;
    word fds, count;              /* an array of int, and how many it has or has room for */
    word flags;                   /* what recvmsg found */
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
    struct rights *r = NULL;
    if (m.count != 0) {
        r = collect(&m, &err);
        if (r == NULL)
            return err;
    }
    word done = send(s, m.data, m.size, r, (word)(f->nonblock || (flags & MSG_DONTWAIT)),
                     (word)((flags & MSG_NOSIGNAL) != 0));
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
    if (flags & ~(MSG_DONTWAIT | MSG_PEEK | MSG_CMSG_CLOEXEC))
        return -EOPNOTSUPP;
    struct proc *p = myproc();
    struct message m;
    if (copyin(p->space, (tryte *)&m, arg(1), sizeof(struct message)) < 0)
        return -EFAULT;
    if (m.size < 0 || m.count < 0)
        return -EINVAL;
    struct rights *r;
    word done = receive(s, m.data, m.size, (word)(f->nonblock || (flags & MSG_DONTWAIT)),
                        (word)((flags & MSG_PEEK) != 0), &r);
    if (done < 0)
        return done;
    word room = m.count;
    m.count = 0;
    m.flags = 0;
    if (r != NULL) {
        tryte fds[4 * NPASS];
        for (word i = 0; i < r->count && i < room; i++) {
            word fd = fdalloc(r->files[i]);
            if (fd < 0)
                break;
            filedup(r->files[i]);
            p->cloexec[fd] = (char)((flags & MSG_CMSG_CLOEXEC) != 0);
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
