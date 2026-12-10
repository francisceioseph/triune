/* pipe.c: pipes. A pipe is one page: its counters, then a ring of octets.
   A reader sleeps while it is empty and a writer while it is full. */
#include "kernel.h"

#define PIPESIZE 2100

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
    word page = kalloc();
    if (page == 0) {
        fileclose(*f0);
        fileclose(*f1);
        return -ENOMEM;
    }
    struct pipe *pi = (struct pipe *)page;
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
    } else {
        pi->readopen = 0;
        wakeup(&pi->nwrite);
    }
    if (!pi->readopen && !pi->writeopen)
        kfree((word)pi);
}

word pipewrite(struct pipe *pi, word src, word n) {
    struct proc *p = myproc();
    word done = 0;
    while (done < n) {
        if (!pi->readopen)
            return done > 0 ? done : -EPIPE;
        if (p->killed)
            return -EINTR;
        if (pi->nwrite == pi->nread + PIPESIZE) {
            wakeup(&pi->nread);
            sleep(&pi->nwrite);
            continue;
        }
        tryte t;
        if (copyin(p->root, &t, src + done, 1) < 0)
            return done > 0 ? done : -EFAULT;
        if (t < 0 || t > 255)
            return done > 0 ? done : -EINVAL;
        pi->data[pi->nwrite % PIPESIZE] = t;
        pi->nwrite++;
        done++;
    }
    wakeup(&pi->nread);
    return done;
}

word piperead(struct pipe *pi, word dst, word n) {
    struct proc *p = myproc();
    while (pi->nread == pi->nwrite && pi->writeopen) {
        if (p->killed)
            return -EINTR;
        sleep(&pi->nread);
    }
    word done = 0;
    while (done < n && pi->nread != pi->nwrite) {
        tryte t = pi->data[pi->nread % PIPESIZE];
        if (copyout(p->root, dst + done, &t, 1) < 0)
            return done > 0 ? done : -EFAULT;
        pi->nread++;
        done++;
    }
    wakeup(&pi->nwrite);
    return done;
}
