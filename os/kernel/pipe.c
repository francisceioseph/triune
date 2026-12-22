/* pipe.c: pipes. A pipe is one page: its counters, then a ring of octets.
   A reader sleeps while it is empty and a writer while it is full. */
#include "kernel.h"

#define PIPESIZE 2100
#define PIPE_BUF 512               /* a write of so many is whole */

struct pipe {
    word nread, nwrite, readopen, writeopen;
    tryte data[PIPESIZE];
};

word pipealloc(struct file **f0, struct file **f1) {
    *f0 = filealloc();
    if (*f0 == NULL)
        return -ENFILE;
    *f1 = filealloc();
    if (*f1 == NULL) {
        fileclose(*f0);
        return -ENFILE;
    }
    if (kcommit(1) < 0) {
        fileclose(*f0);
        fileclose(*f1);
        return -ENOMEM;
    }
    struct pipe *pi = (struct pipe *)kalloc();
    pi->readopen = 1;
    pi->writeopen = 1;
    (*f0)->type = FD_PIPE;
    (*f0)->readable = 1;
    (*f0)->pipe = pi;
    (*f1)->type = FD_PIPE;
    (*f1)->writable = 1;
    (*f1)->pipe = pi;
    return 0;
}

void pipeclose(struct pipe *pi, word writable) {
    if (writable) {
        pi->writeopen = 0;
        wakeup(&pi->nread);
        pollwake();
    } else {
        pi->readopen = 0;
        wakeup(&pi->nwrite);
        pollwake();
    }
    if (!pi->readopen && !pi->writeopen) {
        kfree((word)pi);
        kuncommit(1);
    }
}

/* Whether a read would not wait: something to read, or no writer left. */
word pipe_readable(struct pipe *pi) {
    return pi->nread != pi->nwrite || !pi->writeopen;
}

/* Whether a write of PIPE_BUF octets would not wait. */
word pipe_writable(struct pipe *pi) {
    return (word)(!pi->readopen || pi->nwrite - pi->nread <= PIPESIZE - PIPE_BUF);
}

/* Whether the other side has closed. */
word pipe_over(struct pipe *pi) {
    return (word)(!pi->readopen || !pi->writeopen);
}

/* Writes n octets. Returns how many went in, all of them unless something
   stops it on the way, as a full pipe does with nonblock; or −errno, if none
   did. Up to PIPE_BUF go in together, with those of no other writer between
   them. */
word pipewrite(struct pipe *pi, word src, word n, word nonblock) {
    struct proc *p = myproc();
    word done = 0;
    word err = 0;
    word least = n <= PIPE_BUF ? n : 1;
    while (done < n && err == 0) {
        if (!pi->readopen) {
            signal_pipe();
            err = -EPIPE;
            break;
        }
        if (interrupted(p)) {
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
    while (pi->nread == pi->nwrite && pi->writeopen) {
        if (nonblock)
            return -EAGAIN;
        if (interrupted(p))
            return -ERESTART;
        sleep(&pi->nread);
    }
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
