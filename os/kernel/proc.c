/* proc.c: processes, the scheduler, sleep and wakeup, fork, exit, wait
   and kill.

   The kernel is not preemptive: it runs with interrupts off and gives up
   the processor only in sleep, yield and exit, and one hart at a time is in it
   (hart.c). So sleep needs no lock: a wakeup cannot slip in between testing a
   condition and sleeping on it.
   While a process waits for the disk, only it goes on in the kernel; the
   others run their programs (ADR-0087). */
#include "kernel.h"

#define WNOHANG 1
#define WUNTRACED 2
#define WCONTINUED 8

static struct proc procs[NPROC];
static char kstacks[NPROC * KSTACK];
static word nextpid = 1;
word proc_top;                    /* none from here on was ever used */
static struct proc *initproc;
static word wanted;               /* a process waits to go on in the kernel */

/* What a tick adds to the claim of a process, by its nice value from −20 on:
   729 × 1.25 to the power of it. So one that is nicer by 1 gets a tenth less of a
   processor that two want. */
static const word weight[40] = {
    8, 11, 13, 16, 21, 26, 32, 40, 50, 63, 78, 98, 122, 153, 191, 239, 299, 373, 467,
    583, 729, 911, 1139, 1424, 1780, 2225, 2781, 3476, 4345, 5431, 6789, 8487, 10608,
    13260, 16576, 20719, 25899, 32374, 40468, 50585
};
#define CLAIM_MOST 100000000000   /* 10^11: then all claims get smaller */
static word least;                /* the claim of the last that got its turn */

struct proc *myproc(void) {
    return myhart()->proc;
}

void procinit(void) {
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = &procs[i];
        p->state = UNUSED;
        p->kstack_top = (word)kstacks + (i + 1) * KSTACK;
        p->kstack_top = p->kstack_top / 24 * 24;
    }
}

static void forkret(void);

/* An unused process, set up to start in forkret on its kernel stack, with
   no address space. Returns NULL if the table is full. */
struct proc *allocproc(void) {
    struct proc *p = NULL;
    for (word i = 0; i < NPROC; i++) {
        if (procs[i].state == UNUSED) {
            p = &procs[i];
            break;
        }
    }
    if (p == NULL)
        return NULL;
    if (p - procs >= proc_top)
        proc_top = (word)(p - procs) + 1;
    p->space = NULL;
    p->minflt = 0;
    p->majflt = 0;
    p->cminflt = 0;
    p->borrows = 0;
    p->cmajflt = 0;
    p->cpu = 0;
    p->ccpu = 0;
    p->born = sbi_time();
    p->pid = nextpid;
    nextpid++;
    p->state = USED;
    p->in_kernel = 0;
    p->pgid = 0;
    p->sid = 0;
    p->ran = 0;
    p->stopped = 0;
    p->again = 0;
    p->resumed = 0;
    p->hart = myhart();
    p->nice = 0;
    p->claim = least;
    p->reals = 0;
    reals_forget(p);             /* a hart may have those of who was here */
    p->uid = p->euid = p->suid = 0;
    p->gid = p->egid = p->sgid = 0;
    p->umask = 18;                /* 022 */
    signal_reset(p);
    p->xstate = 0;
    p->chan = NULL;
    p->parent = NULL;
    p->cwd = NULL;
    p->name[0] = 0;
    for (word i = 0; i < NOFILE; i++)
        p->ofile[i] = NULL;
    memset_t((tryte *)&p->tf, 0, (word)sizeof(struct trapframe));
    memset_t((tryte *)&p->ctx, 0, (word)sizeof(struct context));
    p->ctx.ra = (word)forkret;
    p->ctx.sp = p->kstack_top;
    return p;
}

/* Frees a process's memory and returns its slot to the table. */
void freeproc(struct proc *p) {
    if (p->space != NULL)
        space_put(p->space);
    p->space = NULL;
    p->pid = 0;
    p->parent = NULL;
    p->state = UNUSED;
}

/* Where a new process starts, in the kernel: it returns to U through the
   trap frame that fork or exec prepared. The first process execs init. */
static void forkret(void) {
    struct proc *p = myproc();
    if (p == initproc && p->tf.epc == 0) {
        word err;
        p->cwd = namei(NULL, "/", 1, &err);
        if (p->cwd == NULL || kexec("/bin/init", "/bin/init", 10, 1, 0) < 0)
            panic("cannot run /bin/init");
    }
    usertrapret();
}

/* Makes the first process, which will run /bin/init. */
void userinit(void) {
    struct proc *p = allocproc();
    if (p == NULL)
        panic("userinit");
    initproc = p;
    p->pgid = p->pid;
    p->sid = p->pid;
    strncpy_k(p->name, "init", 16);
    p->state = RUNNABLE;
}

/* Runs p until it gives up the processor. Its time is all that passed since
   another stopped, or since the last wait for an interrupt: so one look at the
   clock is enough for each turn. */
static void run(struct proc *p) {
    struct hart *h = myhart();
    p->state = RUNNING;
    p->hart = h;
    h->proc = p;
    if (p->claim > least)
        least = p->claim;
    w_satp(p->space != NULL ? satp_of(p->space->root) : kvm_satp());
    swtch(&h->scheduler, &p->ctx);
    if (p->reals)
        reals_leave(p);
    h->proc = NULL;
    word now = sbi_time();
    p->cpu = p->cpu + now - h->mark;
    p->claim = p->claim + (now - h->mark) * weight[p->nice + 20];
    h->mark = now;
}

/* The claim of p, with the turn that it has. */
word proc_claim(struct proc *p) {
    if (p->state != RUNNING)
        return p->claim;
    return p->claim + (sbi_time() - p->hart->mark) * weight[p->nice + 20];
}

/* Whether p, which is RUNNABLE, may go on now: while one waits for the disk, no
   other goes on in the kernel. */
static word may_run(struct proc *p) {
    return (word)(disk_waiter == NULL || p == disk_waiter || !p->in_kernel);
}

/* The process that had the least time for how nice it is, and of those the first
   after the last one chosen; or NULL. One whose transfer has ended goes first,
   since others may wait for it to leave the kernel. Sets others to how many more
   there are. */
static word others;
static struct proc *choose(void) {
    static word last;
    others = 0;
    if (disk_waiter != NULL && disk_waiter->state == RUNNABLE)
        return disk_waiter;
    struct proc *best = NULL;
    word at = last;
    for (word n = 0; n < proc_top; n++) {
        at++;
        if (at >= proc_top)
            at = 0;
        struct proc *p = &procs[at];
        if (p->state != RUNNABLE)
            continue;
        if (!may_run(p))
            wanted = 1;
        else {
            others++;
            if (best == NULL || p->claim < best->claim)
                best = p;
        }
    }
    if (best != NULL)
        last = (word)(best - procs);
    return best;
}

/* Whether a process waits that has had clearly less than the current one, which
   an interrupt stopped: then it need not wait for the end of the turn. */
word outranked(void) {
    word mine = proc_claim(myproc()) - CLAIM_QUANTUM / 3;
    for (word i = 0; i < proc_top; i++) {
        if (procs[i].state == RUNNABLE && procs[i].claim < mine && may_run(&procs[i]))
            return 1;
    }
    return 0;
}

/* p can go on. One that slept has no claim to the time that others had
   meanwhile, but for a turn: so who waits for a key gets its turn at once, and
   who slept long does not keep the hart for itself. */
void make_ready(struct proc *p) {
    if (p->claim < least - CLAIM_QUANTUM)
        p->claim = least - CLAIM_QUANTUM;
    p->state = RUNNABLE;
    hart_wake(p);
}

/* Has p, which is to end, run soon, however much time it had: that frees what it
   holds. */
void proc_hurry(struct proc *p) {
    if (p->claim > least - CLAIM_QUANTUM)
        p->claim = least - CLAIM_QUANTUM;
}

/* Keeps the claims small enough for a word: what counts is their distance from
   least, and below it no more than a turn. */
static void lower_claims(void) {
    for (word i = 0; i < NPROC; i++) {
        word claim = procs[i].claim - least;
        procs[i].claim = claim < -CLAIM_QUANTUM ? -CLAIM_QUANTUM : claim;
    }
    least = 0;
}

/* Whether a process runs on some hart. */
static word some_running(void) {
    for (word i = 0; i < hart_count(); i++) {
        if (hart_at(i)->proc != NULL)
            return 1;
    }
    return 0;
}

/* Runs processes on this hart, forever. With none to run, the hart waits for an
   interrupt with interrupts on, and lets others into the kernel: only here does
   the kernel take one. */
_Noreturn void scheduler(void) {
    struct hart *h = myhart();
    h->mark = sbi_time();
    for (;;) {
        if (least > CLAIM_MOST)
            lower_claims();
        struct proc *p = choose();
        if (p != NULL) {
            if (others > 1)
                hart_wake_idle();
            run(p);
            continue;
        }
        if (disk_waiter == NULL && !some_running())
            log_commit();         /* an error waits for fsync */
        /* The last one that ran here may end elsewhere, and its tables with it. */
        if (hart_count() > 1)
            w_satp(kvm_satp());
        h->idle = 1;
        kernel_unlock();
        /* First to wait: an interrupt that came just now would be taken before
           WFI, which would then wait for the next. */
        wfi();
        intr_on();
        intr_off();
        kernel_lock();
        h->idle = 0;
        h->mark = sbi_time();
    }
}

/* Returns to the scheduler. The caller has changed the process's state. */
void sched(void) {
    struct proc *p = myproc();
    p->in_kernel = 1;
    swtch(&p->ctx, &myhart()->scheduler);
}

/* Lets others run. The process is on its way back to its program, and needs
   nothing of the kernel. */
void yield(void) {
    struct proc *p = myproc();
    p->state = RUNNABLE;
    p->in_kernel = 0;
    swtch(&p->ctx, &myhart()->scheduler);
}

/* The current process comes from its program: waits until the kernel is
   free. */
void enter_kernel(void) {
    while (disk_waiter != NULL) {
        myproc()->state = RUNNABLE;
        sched();
    }
}

/* It goes back: if others waited for the kernel, they go first, so that a
   process that reads the disk all the time leaves them their turn. */
void leave_kernel(void) {
    if (wanted) {
        wanted = 0;
        yield();
    }
}

/* Sleeps until a wakeup on chan. */
void sleep(void *chan) {
    struct proc *p = myproc();
    p->chan = chan;
    p->state = SLEEPING;
    sched();
    p->chan = NULL;
}

void wakeup(void *chan) {
    for (word i = 0; i < proc_top; i++) {
        struct proc *p = &procs[i];
        if (p->state == SLEEPING && p->chan == chan)
            make_ready(p);
    }
}

struct proc *proc_at(word i) {
    return &procs[i];
}

/* p no longer uses the memory of its parent, which waits for that. */
void give_back(struct proc *p) {
    if (p->borrows) {
        p->borrows = 0;
        wakeup(&p->borrows);
    }
}

/* fork: a copy of the current process. Returns the child's pid to the
   parent; the child returns 0 from the same call.
   If borrow is 1 the child uses the memory of its parent itself, which
   sleeps until the child ends or runs a program, or until SIGKILL (ADR-0082).
   The child starts with sp at stack, if that is not 0. */
word kfork(word borrow, word stack) {
    struct proc *p = myproc();
    struct proc *np = allocproc();
    if (np == NULL)
        return -EAGAIN;
    if (borrow) {
        np->space = p->space;
        np->space->ref++;
    } else {
        np->space = space_fork(p->space);
    }
    if (np->space == NULL) {
        freeproc(np);
        return -ENOMEM;
    }
    np->tf = p->tf;
    np->tf.a0 = 0;
    if (p->reals) {
        reals_leave(p);
        np->reals = 1;
        memmove_t((tryte *)np->real, (tryte *)p->real, (word)sizeof(p->real));
    }
    if (stack != 0)
        np->tf.sp = stack;
    for (word i = 0; i < NOFILE; i++) {
        if (p->ofile[i] != NULL)
            np->ofile[i] = filedup(p->ofile[i]);
        np->cloexec[i] = p->cloexec[i];
    }
    np->cwd = idup(p->cwd);
    strncpy_k(np->name, p->name, 16);
    np->parent = p;
    signal_fork(p, np);
    cred_fork(p, np);
    np->nice = p->nice;
    np->claim = proc_claim(p);
    make_ready(np);
    word pid = np->pid;
    np->borrows = borrow;
    while (np->borrows && !signal_killed(p))
        sleep(&np->borrows);
    return pid;
}

/* Gives the children of p to init. */
static void reparent(struct proc *p) {
    for (word i = 0; i < NPROC; i++) {
        if (procs[i].parent == p) {
            procs[i].parent = initproc;
            if (procs[i].state == ZOMBIE)
                wakeup(initproc);
        }
    }
}

/* Where each process stood before one ended: whether its group was orphaned. */
static word was_orphaned[NPROC];

/* Whether a process is stopped: mostly none is, and then no group matters. */
static word some_stopped(void) {
    for (word i = 0; i < NPROC; i++) {
        if (procs[i].state == STOPPED)
            return 1;
    }
    return 0;
}

/* The groups that the end of a process orphaned, and that have a stopped
   process, get SIGHUP and SIGCONT: no shell is left to continue them. */
static void hang_up_orphans(void) {
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = &procs[i];
        if (p->state == STOPPED && !was_orphaned[i] && orphaned(p->pgid, p->sid)) {
            signal_group(p->pgid, 1);
            signal_group(p->pgid, 18);
        }
    }
}

/* Whether the parent wants no zombie of its children: it ignores SIGCHLD, or
   has SA_NOCLDWAIT. */
static word unwanted(struct proc *parent) {
    return (word)(parent != initproc
                  && (parent->sighandler[17] == 1 || ((int)parent->sigflags[17] & 2)));
}

/* Ends the current process with a wait status (spec: os/interface.md). If
   init ends, the machine stops with init's exit code. */
_Noreturn void kexit(word status) {
    struct proc *p = myproc();
    if (p == initproc) {
        log_commit();
        /* A signal shows as 128 + its number, as shells report it. */
        sbi_exit(status % 256 != 0 ? 128 + status % 256 : status / 256 % 256);
    }
    for (word fd = 0; fd < NOFILE; fd++) {
        if (p->ofile[fd] != NULL) {
            fileclose(p->ofile[fd]);
            p->ofile[fd] = NULL;
        }
    }
    if (p->cwd != NULL)
        iput(p->cwd);
    p->cwd = NULL;
    /* Only the process table's entry waits for the parent. */
    /* It may sleep while a mapped file goes to the disk, and wake without
       the space. */
    struct space *s = p->space;
    p->space = NULL;
    w_satp(kvm_satp());
    space_put(s);
    give_back(p);
    word stopped = some_stopped();
    for (word i = 0; stopped && i < NPROC; i++)
        was_orphaned[i] = (word)(procs[i].state == STOPPED && orphaned(procs[i].pgid, procs[i].sid));
    if (p->sid == p->pid)
        tty_hangup(p->sid);
    reparent(p);
    wakeup(p->parent);
    p->xstate = status;
    p->state = ZOMBIE;
    /* SIGCHLD does nothing by default. */
    if (status % 256 != 0)
        signal_child(p, 2, status % 256);
    else
        signal_child(p, 1, status / 256 % 256);
    if (unwanted(p->parent)) {
        p->parent = initproc;
        wakeup(initproc);
    }
    if (stopped)
        hang_up_orphans();
    sched();
    panic("zombie exit");
}

/* Writes the wait status s as a 4-octet int at user address addr, if it is
   not 0. */
static word put_status(struct proc *p, word addr, word s) {
    tryte octets[4];
    for (word k = 0; k < 4; k++) {
        octets[k] = (tryte)(s % 256);
        s = s / 256;
    }
    return addr != 0 && copyout(p->space, addr, octets, 4) < 0 ? -EFAULT : 0;
}

/* Whether wait4 with pid means child c of p: that one; any, for −1; or those
   of a group, that of p for 0. */
static word meant(struct proc *p, struct proc *c, word pid) {
    if (pid > 0)
        return (word)(c->pid == pid);
    return (word)(pid == -1 || c->pgid == (pid == 0 ? p->pgid : -pid));
}

/* wait4: waits for a child that pid means to end, writes its status to
   status_addr if not 0, and returns its pid. With WNOHANG in options, returns
   0 if none has ended yet; with WUNTRACED and WCONTINUED it also tells, once,
   of one that stopped or goes on. */
word kwait(word pid, word status_addr, word options) {
    struct proc *p = myproc();
    int how = (int)options;
    if (options < 0 || (how & ~(WNOHANG | WUNTRACED | WCONTINUED)) != 0)
        return -EINVAL;
    for (;;) {
        word have = 0;
        for (word i = 0; i < NPROC; i++) {
            struct proc *c = &procs[i];
            if (c->parent != p || c->state == UNUSED)
                continue;
            if (!meant(p, c, pid))
                continue;
            have = 1;
            if (c->state == ZOMBIE) {
                word cpid = c->pid;
                if (put_status(p, status_addr, c->xstate) < 0)
                    return -EFAULT;
                p->cminflt = p->cminflt + c->minflt + c->cminflt;
                p->cmajflt = p->cmajflt + c->majflt + c->cmajflt;
                p->ccpu = p->ccpu + c->cpu + c->ccpu;
                freeproc(c);
                return cpid;
            }
            if ((c->stopped > 0 && (how & WUNTRACED)) || (c->stopped < 0 && (how & WCONTINUED))) {
                word news = c->stopped > 0 ? c->stopped * 256 + 127 : 65535;
                word cpid = c->pid;
                if (put_status(p, status_addr, news) < 0)
                    return -EFAULT;
                c->stopped = 0;
                return cpid;
            }
        }
        if (!have)
            return -ECHILD;
        if (how & WNOHANG)
            return 0;
        if (interrupted(p))
            return -ERESTART;
        sleep(p);
    }
}

/* How many processes there are. */
word proc_count(void) {
    word n = 0;
    for (word i = 0; i < NPROC; i++) {
        if (procs[i].state != UNUSED)
            n++;
    }
    return n;
}

/* The ticks that p has run. */
word proc_ticks(struct proc *p) {
    return p->state == RUNNING ? p->cpu + sbi_time() - p->hart->mark : p->cpu;
}

/* Adds v and a blank to the line at s, whose length is n; returns the new
   length. */
static word put_field(char *s, word n, word v) {
    char digits[20];
    word k = 0;
    if (v < 0) {
        s[n] = '-';
        n++;
        v = -v;
    }
    do {
        digits[k] = (char)('0' + v % 10);
        v = v / 10;
        k++;
    } while (v > 0);
    while (k > 0) {
        k--;
        s[n] = digits[k];
        n++;
    }
    s[n] = ' ';
    return n + 1;
}

/* Milliseconds in ticks. */
static word milliseconds(word ticks) {
    word f = clock_frequency();
    return ticks / f * 1000 + ticks % f * 1000 / f;
}

/* Reads /dev/processes (os/interface.md §3): writes to user address dst the
   lines of the processes from the one at *off in the table on, as many as fit
   in n octets, and moves *off. So a line is always whole, and 0 is the end. */
word proc_table(word dst, word n, word *off) {
    char line[256];
    word done = 0;
    word i = *off;
    for (; i < NPROC; i++) {
        struct proc *p = &procs[i];
        if (p->state == UNUSED || p->state == USED)
            continue;
        word k = put_field(line, 0, p->pid);
        k = put_field(line, k, p->parent != NULL ? p->parent->pid : 0);
        k = put_field(line, k, p->pgid);
        k = put_field(line, k, p->sid);
        k = put_field(line, k, p->uid);
        k = put_field(line, k, p->euid);
        k = put_field(line, k, p->gid);
        k = put_field(line, k, p->egid);
        k = put_field(line, k, tty_number(p->sid));
        line[k] = p->state == ZOMBIE ? 'Z' : p->state == STOPPED ? 'T'
                : p == disk_waiter ? 'D' : p->state == SLEEPING ? 'S' : 'R';
        line[k + 1] = ' ';
        k = k + 2;
        k = put_field(line, k, milliseconds(p->born));
        k = put_field(line, k, milliseconds(proc_ticks(p)));
        k = put_field(line, k, p->space != NULL ? space_size(p->space) : 0);
        k = put_field(line, k, p->nice);
        k = put_field(line, k, p->hart->number);
        for (word c = 0; c < 16 && p->name[c] != 0; c++) {
            /* A name is what a file is called, and may have any octet. */
            line[k] = p->name[c] == '\n' ? '?' : p->name[c];
            k++;
        }
        line[k] = '\n';
        k++;
        if (k > n - done)
            break;
        if (copyout(myproc()->space, dst + done, (tryte *)line, k) < 0)
            return -EFAULT;
        done = done + k;
    }
    if (done == 0 && i < NPROC)
        return -EINVAL;
    *off = i;
    return done;
}
