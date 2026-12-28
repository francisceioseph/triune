/* trace.c: what processes do, for one that watches them (os/interface.md §3,
   ADR-0121). Who opens /dev/trace names processes with ioctl, and reads a record
   for each of their system calls, signals and ends, or samples of where they
   are. A process belongs to at most one such trace, and its children with it. */
#include "kernel.h"

#define NTRACE 4
#define TRACE_PAGES 9
#define TEXT 48                   /* the most octets of a text */

/* As <sys/trace.h> has it. */
struct trace_record {
    long time, took;
    int pid, tid, kind, number;
    long args[5];
    long result;
    int first, second;
    char text[2 * TEXT];
};
#define RECORD ((word)sizeof(struct trace_record))
#define IN_PAGE (PAGE / RECORD)
#define ROOM (TRACE_PAGES * IN_PAGE)
#define SPARE NPROC               /* kept for what cannot wait: signals and ends */

#define KIND_CALL 1
#define KIND_SIGNAL 2
#define KIND_SAMPLE 3
#define KIND_END 4
#define KIND_LOST 5

struct trace {
    word used;
    word root, user;              /* who opened it */
    word processes;               /* how many it follows, */
    word begun;                   /* and whether it ever did */
    word r, w;                    /* records read and written */
    word lost;                    /* those that found no room, not told yet */
    word page[TRACE_PAGES];
};
static struct trace traces[NTRACE];

/* A new trace, for f to hold, or NULL. */
struct trace *trace_open(word *err) {
    for (word i = 0; i < NTRACE; i++) {
        struct trace *tr = &traces[i];
        if (tr->used)
            continue;
        *err = -ENOMEM;
        if (kcommit(TRACE_PAGES) < 0)
            return NULL;
        for (word k = 0; k < TRACE_PAGES; k++)
            tr->page[k] = (word)kalloc();
        tr->used = 1;
        tr->root = (word)(myproc()->euid == 0);
        tr->user = myproc()->euid;
        tr->processes = 0;
        tr->begun = 0;
        tr->r = 0;
        tr->w = 0;
        tr->lost = 0;
        return tr;
    }
    *err = -EBUSY;
    return NULL;
}

void trace_close(struct trace *tr) {
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (p->trace == tr)
            p->trace = NULL;
    }
    for (word k = 0; k < TRACE_PAGES; k++)
        kfree(tr->page[k]);
    kuncommit(TRACE_PAGES);
    tr->used = 0;
    wakeup(&tr->w);
}

static struct trace_record *record_at(struct trace *tr, word i) {
    word k = i % ROOM;
    return (struct trace_record *)(tr->page[k / IN_PAGE] + k % IN_PAGE * RECORD);
}

/* Adds rec, if that leaves spare places. Returns whether it did. */
static word put(struct trace *tr, struct trace_record *rec, word spare) {
    word room = ROOM - spare - (tr->w - tr->r);
    if (tr->lost > 0 && room > 1) {
        struct trace_record *l = record_at(tr, tr->w);
        memset_t((tryte *)l, 0, RECORD);
        l->kind = KIND_LOST;
        l->time = rec->time;
        l->number = (int)tr->lost;
        tr->lost = 0;
        tr->w++;
        room--;
    }
    if (room < 1)
        return 0;
    *record_at(tr, tr->w) = *rec;
    tr->w++;
    wakeup(&tr->r);
    pollwake();
    return 1;
}

static word microseconds(word ticks) {
    word f = clock_frequency();
    return ticks / f * 1000000 + ticks % f * 1000000 / f;
}

static void begin_record(struct trace_record *rec, word kind, word number) {
    memset_t((tryte *)rec, 0, RECORD);
    rec->time = (long)microseconds(sbi_time());
    rec->pid = (int)myproc()->pid;
    rec->tid = (int)mythread()->tid;
    rec->kind = (int)kind;
    rec->number = (int)number;
}

/* Adds a record that cannot wait. */
static void put_now(struct trace *tr, struct trace_record *rec, word spare) {
    if (!put(tr, rec, spare))
        tr->lost++;
}

/* The string at user address addr, or as much of it as fits, after what rec
   has. */
static word put_string(struct trace_record *rec, word at, word addr) {
    word n = 0;
    while (n < TEXT) {
        tryte c;
        if (copyin(myproc()->space, &c, addr + n, 1) < 0 || c == 0)
            break;
        rec->text[at + n] = (char)(int)c;
        n++;
    }
    return n;
}

/* n octets at user address addr. */
static void put_data(struct trace_record *rec, word addr, word n) {
    if (n <= 0)
        return;
    if (n > TEXT)
        n = TEXT;
    if (copyin(myproc()->space, (tryte *)rec->text, addr, n) == 0)
        rec->first = (int)n;
}

/* Which arguments of a call are paths: 10 × the first + the second, numbered
   from 1. */
static word paths_of(word number) {
    switch (number) {
    case 49: case 221:
        return 10;                /* chdir, execve */
    case 34: case 35: case 48: case 53: case 54: case 56: case 78: case 79: case 88: case 439:
        return 20;                /* mkdirat, unlinkat, faccessat, fchmodat, fchownat,
                                     openat, readlinkat, newfstatat, utimensat */
    case 36:
        return 13;                /* symlinkat */
    case 37: case 38:
        return 24;                /* linkat, renameat */
    }
    return 0;
}

/* Does the call number for a process that is followed. */
void trace_call(word number, void (*call)(void)) {
    struct proc *p = myproc();
    struct trace_record rec;
    begin_record(&rec, KIND_CALL, number);
    word start = sbi_time();
    for (word i = 0; i < 5; i++)
        rec.args[i] = (long)arg(i);
    word paths = paths_of(number);
    if (paths != 0) {
        rec.first = (int)put_string(&rec, 0, arg(paths / 10 - 1));
        if (paths % 10 != 0)
            rec.second = (int)put_string(&rec, rec.first, arg(paths % 10 - 1));
    }
    if (number == 64)
        put_data(&rec, arg(1), arg(2));
    if (number == 93 || number == 94) {
        /* It does not come back. */
        rec.took = -1;
        put_now(p->trace, &rec, SPARE);
        call();
    }
    word buffer = arg(1);
    call();
    word r = mythread()->tf.a0;
    rec.result = (long)r;
    rec.took = (long)microseconds(sbi_time() - start);
    if (number == 63)
        put_data(&rec, buffer, r);
    /* The process waits for room, so that no call is missed, but for its signals. */
    for (;;) {
        struct trace *tr = p->trace;
        if (tr == NULL || put(tr, &rec, SPARE))
            return;
        if (interrupted()) {
            tr->lost++;
            return;
        }
        sleep(&tr->w);
    }
}

/* The current process gets the signal s, which handler acts on. */
void trace_signal(word s, word from, word handler) {
    struct trace_record rec;
    begin_record(&rec, KIND_SIGNAL, s);
    rec.args[0] = (long)from;
    rec.args[1] = (long)handler;
    put_now(myproc()->trace, &rec, 1);
}

/* The timer stopped the current thread in its program: where that is. */
void trace_sample(void) {
    struct thread *t = mythread();
    struct trace *tr = t->proc->trace;
    if (!t->proc->sampled)
        return;
    struct trace_record rec;
    begin_record(&rec, KIND_SAMPLE, 0);
    rec.args[0] = (long)t->tf.epc;
    rec.args[1] = (long)t->tf.ra;
    while (rec.first < 15 && t->proc->name[rec.first] != 0) {
        rec.text[rec.first] = t->proc->name[rec.first];
        rec.first++;
    }
    put_now(tr, &rec, SPARE);
}

/* The process p goes with the trace of the one that made it. */
void trace_fork(struct proc *from, struct proc *p) {
    p->trace = from->trace;
    p->sampled = from->sampled;
    p->followed = from->followed;
    if (p->trace != NULL)
        p->trace->processes++;
}

/* The current process is followed no more: it ended with status, or, for −1,
   runs a program as another user. */
void trace_end(word status) {
    struct proc *p = myproc();
    struct trace *tr = p->trace;
    struct trace_record rec;
    begin_record(&rec, KIND_END, status);
    put_now(tr, &rec, 0);
    p->trace = NULL;
    tr->processes--;
    wakeup(&tr->r);
    pollwake();
}

/* The current process runs another program. */
void trace_exec(void) {
    struct proc *p = myproc();
    if (!p->trace->root && (p->uid != p->euid || p->gid != p->egid))
        trace_end(-1);
}

/* ioctl: follows the process pid, or the current one for 0. */
word trace_ioctl(struct trace *tr, word request, word pid) {
    if (request != TRACE_CALLS && request != TRACE_SAMPLES)
        return -ENOTTY;
    struct proc *me = myproc();
    struct proc *p = NULL;
    for (word i = 0; i < NPROC; i++) {
        struct proc *q = proc_at(i);
        if (q->state == ALIVE && q->pid == (pid == 0 ? me->pid : pid))
            p = q;
    }
    if (p == NULL)
        return -ESRCH;
    if (me->euid != 0 && (p->uid != me->euid || p->euid != me->euid || p->suid != me->euid
                          || p->gid != p->egid || p->sgid != p->egid))
        return -EPERM;
    if (p->trace != NULL && p->trace != tr)
        return -EBUSY;
    if (p->trace == NULL) {
        p->trace = tr;
        p->followed = 0;
        p->sampled = 0;
        tr->processes++;
        tr->begun = 1;
    }
    if (request == TRACE_CALLS)
        p->followed = 1;
    else
        p->sampled = 1;
    return 0;
}

/* Whether a read would not wait. */
word trace_readable(struct trace *tr) {
    return (word)(tr->w > tr->r || (tr->begun && tr->processes == 0));
}

/* Reads whole records, as many as there are and fit; 0 when no process is left. */
word trace_read(struct trace *tr, word dst, word n, word nonblock) {
    if (n < RECORD)
        return -EINVAL;
    while (tr->w == tr->r) {
        if (tr->begun && tr->processes == 0)
            return 0;
        if (nonblock)
            return -EAGAIN;
        if (interrupted())
            return -ERESTART;
        sleep(&tr->r);
    }
    word done = 0;
    while (tr->r < tr->w && done + RECORD <= n) {
        if (copyout(myproc()->space, dst + done, (tryte *)record_at(tr, tr->r), RECORD) < 0)
            return done > 0 ? done : -EFAULT;
        tr->r++;
        done = done + RECORD;
    }
    wakeup(&tr->w);
    return done;
}
