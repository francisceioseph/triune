/* pipe.c: pipes. A pipe is one page: its counters, then a ring of octets.
   A reader sleeps while it is empty and a writer while it is full. */
#include "kernel.h"

#define PIPESIZE 2100
#define PIPE_BUF 512               /* a write of so many is whole */

struct pipe {
    word nread, nwrite;
    word readopen, writeopen;     /* how many can read it, and write */
    word ends;                    /* how many were not closed */
    word named;                   /* the pipe of a fifo, which begins without ends, */
    word readers, writers;        /* and how many of each there ever were */
    struct rights *rights;        /* descriptors on their way (socket.c) */
    tryte data[PIPESIZE];
};

/* A pipe with both its ends, or NULL if there is no memory. */
struct pipe *pipenew(void) {
    if (kcommit(1) < 0)
        return NULL;
    struct pipe *pi = (struct pipe *)kalloc();
    pi->nread = 0;
    pi->nwrite = 0;
    pi->readopen = 1;
    pi->writeopen = 1;
    pi->ends = 2;
    pi->named = 0;
    pi->readers = pi->writers = 0;
    pi->rights = NULL;
    return pi;
}

word pipealloc(struct file **f0, struct file **f1) {
    *f0 = filealloc();
    if (*f0 == NULL)
        return -ENFILE;
    *f1 = filealloc();
    if (*f1 == NULL) {
        fileclose(*f0);
        return -ENFILE;
    }
    struct pipe *pi = pipenew();
    if (pi == NULL) {
        fileclose(*f0);
        fileclose(*f1);
        return -ENOMEM;
    }
    (*f0)->type = FD_PIPE;
    (*f0)->readable = 1;
    (*f0)->pipe = pi;
    (*f1)->type = FD_PIPE;
    (*f1)->writable = 1;
    (*f1)->pipe = pi;
    return 0;
}

/* Nothing goes through one end any more, which stays. Those who wait at the same
   end look again too. */
void pipeshut(struct pipe *pi, word writable) {
    if (writable)
        pi->writeopen = 0;
    else
        pi->readopen = 0;
    wakeup(&pi->nread);
    wakeup(&pi->nwrite);
    pollwake();
}

void pipeclose(struct pipe *pi, word writable) {
    pipeshut(pi, writable);
    pi->ends--;
    if (pi->ends == 0) {
        kfree((word)pi);
        kuncommit(1);
    }
}

/* A new end, or both, of the pipe of a fifo. The first makes it one. */
void pipe_open(struct pipe *pi, word readable, word writable) {
    if (!pi->named) {
        pi->named = 1;
        pi->readopen = pi->writeopen = pi->ends = 0;
    }
    pi->ends++;
    pi->readopen = pi->readopen + readable;
    pi->readers = pi->readers + readable;
    pi->writeopen = pi->writeopen + writable;
    pi->writers = pi->writers + writable;
    wakeup(&pi->nread);
    wakeup(&pi->nwrite);
    pollwake();
}

/* Waits for somebody at the other end of a fifo, who may have gone again already.
   With nonblock who reads goes on alone, and who writes gets an error. */
word pipe_meet(struct pipe *pi, word readable, word writable, word nonblock) {
    if (readable && writable)
        return 0;
    word readers = pi->readers, writers = pi->writers;
    while (readable ? pi->writeopen == 0 && pi->writers == writers
                    : pi->readopen == 0 && pi->readers == readers) {
        if (nonblock)
            return readable ? 0 : -ENXIO;
        if (interrupted())
            return -ERESTART;
        sleep(readable ? &pi->nread : &pi->nwrite);
    }
    return 0;
}

/* An end of a fifo is closed. Returns whether it was the last: what nobody read is
   gone then, with the pipe. */
word pipe_leave(struct pipe *pi, word readable, word writable) {
    pi->readopen = pi->readopen - readable;
    pi->writeopen = pi->writeopen - writable;
    pi->ends--;
    wakeup(&pi->nread);
    wakeup(&pi->nwrite);
    pollwake();
    if (pi->ends > 0)
        return 0;
    kfree((word)pi);
    kuncommit(1);
    return 1;
}

/* Whether a read would not wait: something to read, or an end that is shut. */
word pipe_readable(struct pipe *pi) {
    return pi->nread != pi->nwrite || pipe_over(pi);
}

/* Whether a write of PIPE_BUF octets would not wait. */
word pipe_writable(struct pipe *pi) {
    return (word)(!pi->readopen || !pi->writeopen || pi->nwrite - pi->nread <= PIPESIZE - PIPE_BUF);
}

/* Whether the other side has closed; to poll, who reads a fifo to which nobody ever
   wrote is before that, not after it. */
word pipe_over(struct pipe *pi) {
    return (word)(!pi->readopen || (!pi->writeopen && !(pi->named && pi->writers == 0)));
}

/* For sockets: the descriptors on their way, and the numbers of the octets that
   the next read and the next write begin with. */
struct rights **pipe_rights(struct pipe *pi) {
    return &pi->rights;
}

word pipe_start(struct pipe *pi) {
    return pi->nread;
}

word pipe_end(struct pipe *pi) {
    return pi->nwrite;
}

/* Puts back what was read since octet start. */
void pipe_unread(struct pipe *pi, word start) {
    pi->nread = start;
    wakeup(&pi->nread);
}

/* Waits until there is something to read: 1; or 0 if nothing will come, or
   −errno. */
word pipe_wait(struct pipe *pi, word nonblock) {
    while (pi->readopen && pi->nread == pi->nwrite && pi->writeopen) {
        if (nonblock)
            return -EAGAIN;
        if (interrupted())
            return -ERESTART;
        sleep(&pi->nread);
    }
    return (word)(pi->readopen && pi->nread != pi->nwrite);
}

/* How much a write of n octets puts in at once, at least. */
static word least_of(word n) {
    return n <= PIPE_BUF ? n : 1;
}

/* Waits until a write of n octets can begin, or would fail: 0, or −errno. */
word pipe_room(struct pipe *pi, word n, word nonblock) {
    while (pi->readopen && pi->writeopen && pi->nwrite + least_of(n) > pi->nread + PIPESIZE) {
        if (nonblock)
            return -EAGAIN;
        if (interrupted())
            return -ERESTART;
        wakeup(&pi->nread);
        sleep(&pi->nwrite);
    }
    return 0;
}

/* Writes n octets. Returns how many went in, all of them unless something
   stops it on the way, as a full pipe does with nonblock; or −errno, if none
   did. Up to PIPE_BUF go in together, with those of no other writer between
   them. If nobody will read them, a signal says so, unless it is quiet. */
word pipewrite(struct pipe *pi, word src, word n, word nonblock, word quiet) {
    struct proc *p = myproc();
    word done = 0;
    word err = 0;
    word least = least_of(n);
    while (done < n && err == 0) {
        if (!pi->readopen || !pi->writeopen) {
            if (!quiet)
                signal_pipe();
            err = -EPIPE;
            break;
        }
        if (interrupted()) {
            err = -ERESTART;
            break;
        }
        if (pi->nwrite + least > pi->nread + PIPESIZE) {
            if (nonblock) {
                err = -EAGAIN;
                break;
            }
            wakeup(&pi->nread);
            sleep(&pi->nwrite);
            continue;
        }
        /* A run of trytes into the ring, up to its end or the room left. */
        word at = pi->nwrite % PIPESIZE;
        word m = n - done;
        if (m > PIPESIZE - at)
            m = PIPESIZE - at;
        if (m > pi->nread + PIPESIZE - pi->nwrite)
            m = pi->nread + PIPESIZE - pi->nwrite;
        if (copyin(p->space, &pi->data[at], src + done, m) < 0) {
            err = -EFAULT;
            break;
        }
        for (word k = 0; k < m; k++) {
            tryte t = pi->data[at + k];
            if (t < 0 || t > 255) {
                err = -EINVAL;
                m = k;            /* those before it go in */
            }
        }
        if (pi->nwrite == pi->nread)
            pollwake();
        pi->nwrite = pi->nwrite + m;
        done = done + m;
        least = 1;                /* the rest has its room */
    }
    wakeup(&pi->nread);
    return done > 0 ? done : err;
}

word piperead(struct pipe *pi, word dst, word n, word nonblock) {
    struct proc *p = myproc();
    if (n == 0)
        return 0;
    word some = pipe_wait(pi, nonblock);
    if (some <= 0)
        return some;
    word done = 0;
    word was = pipe_writable(pi);
    while (done < n && pi->nread != pi->nwrite) {
        /* A run of trytes out of the ring, up to its end or what it holds. */
        word at = pi->nread % PIPESIZE;
        word m = n - done;
        if (m > PIPESIZE - at)
            m = PIPESIZE - at;
        if (m > pi->nwrite - pi->nread)
            m = pi->nwrite - pi->nread;
        if (copyout(p->space, dst + done, &pi->data[at], m) < 0)
            return done > 0 ? done : -EFAULT;
        pi->nread = pi->nread + m;
        done = done + m;
    }
    wakeup(&pi->nwrite);
    if (!was && pipe_writable(pi))
        pollwake();
    return done;
}
