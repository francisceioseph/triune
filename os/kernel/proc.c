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
static struct thread threads[NTHREAD];
static word nextpid = 1;          /* threads have numbers from it too */
word thread_top;                  /* none from here on was ever used */
static struct proc *initproc;
static word wanted;               /* a thread waits to go on in the kernel */

/* What a tick adds to the claim of a thread, by the nice value of its process from −20 on:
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
    struct thread *t = mythread();
    return t != NULL ? t->proc : NULL;
}

void procinit(void) {
    for (word i = 0; i < NPROC; i++)
        procs[i].state = UNUSED;
    for (word i = 0; i < NTHREAD; i++) {
        threads[i].state = UNUSED;
        threads[i].has_stack = 0;
        threads[i].kstack_top = (KSTACKS + (4 * i + 1 + KSTACK_PAGES) * PAGE - 24) / 24 * 24;
    }
}

/* Gives t, which has none, a kernel stack. Returns 0, or −ENOMEM. */
static word stack_new(struct thread *t) {
    if (kcommit(KSTACK_PAGES) < 0)
        return -ENOMEM;
    word at = KSTACKS + (4 * (word)(t - threads) + 1) * PAGE;
    for (word k = 0; k < KSTACK_PAGES; k++)
        *kstack_entry(at + k * PAGE) = 9 * kalloc_raw() + PTE_STACK;
    sfence_all();
    t->has_stack = 1;
    return 0;
}

/* A thread that ends leaves its stack to the next in its place. When memory is
   short, one that no thread uses is given back. */
void stacks_reclaim(void) {
    for (word i = 0; i < thread_top; i++) {
        struct thread *t = &threads[i];
        if (t->state != UNUSED || !t->has_stack)
            continue;
        t->has_stack = 0;
        word pages[KSTACK_PAGES];
        for (word k = 0; k < KSTACK_PAGES; k++) {
            word *e = kstack_entry(KSTACKS + (4 * i + 1 + k) * PAGE);
            pages[k] = (*e - PTE_STACK) / 9;
            *e = 0;
        }
        sfence_all();             /* no hart finds them any more */
        for (word k = 0; k < KSTACK_PAGES; k++)
            kfree(pages[k]);
        kuncommit(KSTACK_PAGES);
        return;
    }
}

/* The pages of the stacks that no thread uses. */
word stacks_idle(void) {
    word n = 0;
    for (word i = 0; i < thread_top; i++) {
        if (threads[i].state == UNUSED && threads[i].has_stack)
            n = n + KSTACK_PAGES;
    }
    return n;
}

static void forkret(void);

/* An unused thread, set up to start in forkret on its kernel stack, in process
   p. Returns NULL if the table or the memory is full. */
static struct thread *allocthread(struct proc *p, word tid) {
    struct thread *t = NULL;
    for (word i = 0; i < NTHREAD && t == NULL; i++) {
        if (threads[i].state == UNUSED)
            t = &threads[i];
    }
    if (t == NULL)
        return NULL;
    if (t - threads >= thread_top)
        thread_top = (word)(t - threads) + 1;
    t->state = USED;
    if (!t->has_stack && stack_new(t) < 0) {
        t->state = UNUSED;
        return NULL;
    }
    t->tid = tid;
    t->proc = p;
    t->chan = NULL;
    t->rests = 0;
    t->in_kernel = 0;
    t->hart = myhart();
    t->claim = least;
    t->cpu = 0;
    t->reals = 0;
    reals_forget(t);             /* a hart may have those of who was here */
    t->again = 0;
    t->resumed = 0;
    t->clear = 0;
    t->futex = NULL;
    for (word i = 0; i < NHELD; i++)
        t->held[i] = NULL;
    signal_begin(t);
    memset_t((tryte *)&t->tf, 0, (word)sizeof(struct trapframe));
    memset_t((tryte *)&t->ctx, 0, (word)sizeof(struct context));
    t->ctx.ra = (word)forkret;
    t->ctx.sp = t->kstack_top;
    p->threads++;
    return t;
}

static word threads_full(void) {
    for (word i = 0; i < NTHREAD; i++) {
        if (threads[i].state == UNUSED)
            return 0;
    }
    return 1;
}

/* An unused process with a thread, which *first gets, and no address space.
   Returns NULL if a table or the memory is full. */
struct proc *allocproc(struct thread **first) {
    struct proc *p = NULL;
    for (word i = 0; i < NPROC; i++) {
        if (procs[i].state == UNUSED) {
            p = &procs[i];
            break;
        }
    }
    if (p == NULL)
        return NULL;
    p->threads = 0;
    *first = allocthread(p, nextpid);
    if (*first == NULL)
        return NULL;
    p->pid = nextpid;
    nextpid++;
    p->state = USED;
    p->survivor = NULL;
    p->space = NULL;
    memset_t((tryte *)&p->used, 0, (word)sizeof(struct usage));
    memset_t((tryte *)&p->cused, 0, (word)sizeof(struct usage));
    p->trace = NULL;
    p->borrows = 0;
    p->cpu = 0;
    p->ccpu = 0;
    p->born = sbi_time();
    p->hart = myhart()->number;
    p->pgid = 0;
    p->sid = 0;
    p->ran = 0;
    p->halted = 0;
    p->stopped = 0;
    p->nice = 0;
    p->uid = p->euid = p->suid = 0;
    p->gid = p->egid = p->sgid = 0;
    p->ngroups = 0;
    p->umask = 18;                /* 022 */
    signal_reset(p);
    p->xstate = 0;
    p->parent = NULL;
    p->cwd = NULL;
    p->name[0] = 0;
    for (word i = 0; i < NOFILE; i++)
        p->ofile[i] = NULL;
    return p;
}

/* Frees a process's memory and returns its slot to the table, after its last
   thread. */
void freeproc(struct proc *p) {
    if (p->space != NULL)
        space_put(p->space);
    p->space = NULL;
    p->pid = 0;
    p->parent = NULL;
    p->state = UNUSED;
}

/* Where a new thread starts, in the kernel: it returns to U through the trap
   frame that fork, clone or exec prepared. The first process execs init. */
static void forkret(void) {
    struct proc *p = myproc();
    if (p == initproc && mythread()->tf.epc == 0) {
        word err;
        p->cwd = namei(NULL, "/", 1, &err);
        if (p->cwd == NULL || kexec("/bin/init", "/bin/init", 10, 1, 0) < 0)
            panic("cannot run /bin/init");
    }
    to_program();
}

/* Makes the first process, which will run /bin/init. */
void userinit(void) {
    struct thread *t;
    struct proc *p = allocproc(&t);
    if (p == NULL)
        panic("userinit");
    initproc = p;
    p->pgid = p->pid;
    p->sid = p->pid;
    strncpy_k(p->name, "init", 16);
    p->state = ALIVE;
    t->state = RUNNABLE;
}

/* Runs t until it gives up the processor. Its time is all that passed since
   another stopped, or since the last wait for an interrupt: so one look at the
   clock is enough for each turn. */
static void run(struct thread *t) {
    struct hart *h = myhart();
    struct proc *p = t->proc;
    t->state = RUNNING;
    t->hart = h;
    p->hart = h->number;
    h->thread = t;
    if (h->gave != NULL && h->gave != t)
        h->gave->proc->used.turns++;
    h->gave = NULL;
    if (t->claim > least)
        least = t->claim;
    w_satp(p->space != NULL ? satp_of(p->space->root) : kvm_satp());
    swtch(&h->scheduler, &t->ctx);
    if (t->reals)
        reals_leave(t);
    h->thread = NULL;
    word now = sbi_time();
    p->cpu = p->cpu + now - h->mark;
    t->cpu = t->cpu + now - h->mark;
    t->claim = t->claim + (now - h->mark) * weight[p->nice + 20];
    h->mark = now;
}

/* The claim of t, with the turn that it has. */
word claim_of(struct thread *t) {
    if (t->state != RUNNING)
        return t->claim;
    return t->claim + (sbi_time() - t->hart->mark) * weight[t->proc->nice + 20];
}

/* Whether t, which is RUNNABLE, may go on now: while one waits for the disk, no
   other goes on in the kernel. */
static word may_run(struct thread *t) {
    return (word)(disk_waiter == NULL || t == disk_waiter || !t->in_kernel);
}

/* The thread that had the least time for how nice it is, and of those the first
   after the last one chosen; or NULL. One whose transfer has ended goes first,
   since others may wait for it to leave the kernel. Sets others to how many more
   there are. */
static word others;
static struct thread *choose(void) {
    static word last;
    others = 0;
    if (disk_waiter != NULL && disk_waiter->state == RUNNABLE)
        return disk_waiter;
    struct thread *best = NULL;
    word at = last;
    for (word n = 0; n < thread_top; n++) {
        at++;
        if (at >= thread_top)
            at = 0;
        struct thread *t = &threads[at];
        if (t->state != RUNNABLE)
            continue;
        if (!may_run(t))
            wanted = 1;
        else {
            others++;
            if (best == NULL || t->claim < best->claim)
                best = t;
        }
    }
    if (best != NULL)
        last = (word)(best - threads);
    return best;
}

/* Whether a thread waits that has had clearly less than the current one, which
   an interrupt stopped: then it need not wait for the end of the turn. */
word outranked(void) {
    word mine = claim_of(mythread()) - CLAIM_QUANTUM / 3;
    for (word i = 0; i < thread_top; i++) {
        if (threads[i].state == RUNNABLE && threads[i].claim < mine && may_run(&threads[i]))
            return 1;
    }
    return 0;
}

/* t can go on. One that slept has no claim to the time that others had
   meanwhile, but for a turn: so who waits for a key gets its turn at once, and
   who slept long does not keep the hart for itself. */
void make_ready(struct thread *t) {
    if (t->claim < least - CLAIM_QUANTUM)
        t->claim = least - CLAIM_QUANTUM;
    t->state = RUNNABLE;
    hart_wake(t);
}

/* Has t, which is to end, run soon, however much time it had: that frees what it
   holds. */
void thread_hurry(struct thread *t) {
    if (t->claim > least - CLAIM_QUANTUM)
        t->claim = least - CLAIM_QUANTUM;
}

/* Keeps the claims small enough for a word: what counts is their distance from
   least, and below it no more than a turn. */
static void lower_claims(void) {
    for (word i = 0; i < thread_top; i++) {
        word claim = threads[i].claim - least;
        threads[i].claim = claim < -CLAIM_QUANTUM ? -CLAIM_QUANTUM : claim;
    }
    least = 0;
}

/* Whether a program runs on some hart. */
static word some_running(void) {
    for (word i = 0; i < hart_count(); i++) {
        if (hart_at(i)->thread != NULL)
            return 1;
    }
    return 0;
}

/* Runs threads on this hart, forever. With none to run, the hart waits for an
   interrupt with interrupts on, and lets others into the kernel: only here does
   the kernel take one. */
_Noreturn void scheduler(void) {
    struct hart *h = myhart();
    h->mark = sbi_time();
    for (;;) {
        if (least > CLAIM_MOST)
            lower_claims();
        struct thread *t = choose();
        if (t != NULL) {
            if (others > 1)
                hart_wake_idle();
            run(t);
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

/* Returns to the scheduler. The caller has changed the thread's state. */
void sched(void) {
    struct thread *t = mythread();
    t->in_kernel = 1;
    swtch(&t->ctx, &myhart()->scheduler);
}

/* Lets others run. The thread is on its way back to its program, and needs
   nothing of the kernel. */
void yield(void) {
    struct thread *t = mythread();
    t->state = RUNNABLE;
    t->in_kernel = 0;
    myhart()->gave = t;
    swtch(&t->ctx, &myhart()->scheduler);
}

/* The current thread comes from its program: waits until the kernel is
   free. */
void enter_kernel(void) {
    while (disk_waiter != NULL) {
        mythread()->state = RUNNABLE;
        sched();
    }
}

/* It goes back: if others waited for the kernel, they go first, so that a
   program that reads the disk all the time leaves them their turn. */
void leave_kernel(void) {
    if (wanted) {
        wanted = 0;
        yield();
    }
}

/* Sleeps until a wakeup on chan, or until the first tick of the timer after
   deadline, if that is not 0. */
void sleep_until(void *chan, word deadline) {
    struct thread *t = mythread();
    t->proc->used.waits++;
    t->chan = chan;
    t->rests = deadline;
    t->state = SLEEPING;
    sched();
    t->chan = NULL;
    t->rests = 0;
}

void sleep(void *chan) {
    sleep_until(chan, 0);
}

void wakeup(void *chan) {
    for (word i = 0; i < thread_top; i++) {
        struct thread *t = &threads[i];
        if (t->state == SLEEPING && t->chan == chan)
            make_ready(t);
    }
}

struct proc *proc_at(word i) {
    return &procs[i];
}

struct thread *thread_at(word i) {
    return &threads[i];
}

/* Another thread of the current process, which starts where this one is, with
   sp at stack and tp at tls, and gets 0 from the call. clear is the word to set
   to 0 when it ends, or 0. Returns its number, or −errno. */
word thread_new(word stack, word tls, word clear) {
    struct thread *me = mythread();
    struct thread *t = allocthread(me->proc, nextpid);
    if (t == NULL)
        return -EAGAIN;
    nextpid++;
    t->tf = me->tf;
    t->tf.a0 = 0;
    t->tf.sp = stack;
    t->tf.tp = tls;
    t->clear = clear;
    t->sigblocked = me->sigblocked;
    t->claim = claim_of(me);
    word tid = t->tid;
    make_ready(t);
    return tid;
}

/* Lets go of the files that the current call used. */
void let_go_files(void) {
    struct thread *t = mythread();
    if (t->held[0] == NULL)       /* the first is always taken first */
        return;
    for (word i = 0; i < NHELD; i++) {
        struct file *f = t->held[i];
        t->held[i] = NULL;
        if (f != NULL)
            fileclose(f);
    }
}

/* Ends the current thread. The last one ends the process, with status. */
_Noreturn void thread_end(word status) {
    struct thread *t = mythread();
    struct proc *p = t->proc;
    let_go_files();
    if (t->clear != 0) {
        word zero = 0;
        word at = t->clear;
        t->clear = 0;
        copyout(p->space, at, (tryte *)&zero, 3);
        futex_wake(at, 1);
    }
    /* Nothing from here on lets another thread into the kernel. */
    if (p->threads == 1)
        kexit(status);
    p->threads--;
    if (p->survivor != NULL)
        wakeup(&p->threads);
    reals_forget(t);
    t->reals = 0;
    t->state = UNUSED;            /* others may have it once the lock is free */
    sched();
    panic("thread end");
}

/* Ends all other threads of the process: where they run, at the call from this
   hart, and where they sleep, once they are out of the call. A thread that
   another ends the same way does not return. */
void alone(void) {
    struct thread *t = mythread();
    struct proc *p = t->proc;
    if (signal_doomed(t))
        thread_end(0);
    p->survivor = t;
    for (word i = 0; p->threads > 1 && i < thread_top; i++) {
        struct thread *u = &threads[i];
        if (u->state == UNUSED || u->proc != p || u == t)
            continue;
        thread_hurry(u);
        if (u->state == SLEEPING || u->state == STOPPED)
            make_ready(u);
        else if (u->state == RUNNING)
            hart_poke(u);
    }
    while (p->threads > 1)
        sleep(&p->threads);
    p->survivor = NULL;
}

/* p no longer uses the memory of its parent, which waits for that. */
void give_back(struct proc *p) {
    if (p->borrows) {
        p->borrows = 0;
        wakeup(&p->borrows);
    }
}

/* fork: a copy of the current process with the current thread alone. Returns the child's pid to the
   parent; the child returns 0 from the same call.
   If borrow is 1 the child uses the memory of its parent itself, which
   sleeps until the child ends or runs a program, or until SIGKILL (ADR-0082).
   The child starts with sp at stack, if that is not 0. */
word kfork(word borrow, word stack) {
    struct thread *t = mythread();
    struct proc *p = t->proc;
    struct thread *nt;
    struct proc *np = allocproc(&nt);
    if (np == NULL)
        return proc_count() == NPROC || threads_full() ? -EAGAIN : -ENOMEM;
    if (borrow) {
        np->space = p->space;
        np->space->ref++;
    } else {
        np->space = space_fork(p->space);
    }
    if (np->space == NULL) {
        nt->state = UNUSED;
        freeproc(np);
        return -ENOMEM;
    }
    nt->tf = t->tf;
    nt->tf.a0 = 0;
    if (t->reals) {
        reals_leave(t);
        nt->reals = 1;
        memmove_t((tryte *)nt->real, (tryte *)t->real, (word)sizeof(t->real));
    }
    if (stack != 0)
        nt->tf.sp = stack;
    for (word i = 0; i < NOFILE; i++) {
        if (p->ofile[i] != NULL && p->cloexec[i] < 2)
            np->ofile[i] = filedup(p->ofile[i]);
        np->cloexec[i] = p->cloexec[i];
    }
    np->cwd = idup(p->cwd);
    strncpy_k(np->name, p->name, 16);
    np->parent = p;
    signal_fork(t, nt);
    cred_fork(p, np);
    np->nice = p->nice;
    trace_fork(p, np);
    nt->claim = claim_of(t);
    np->state = ALIVE;
    np->borrows = borrow;
    word pid = np->pid;
    make_ready(nt);
    while (np->borrows && !signal_killed())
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
        if (procs[i].state == ALIVE && procs[i].halted)
            return 1;
    }
    return 0;
}

/* The groups that the end of a process orphaned, and that have a stopped
   process, get SIGHUP and SIGCONT: no shell is left to continue them. */
static void hang_up_orphans(void) {
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = &procs[i];
        if (p->state == ALIVE && p->halted && !was_orphaned[i] && orphaned(p->pgid, p->sid)) {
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
    let_go_files();
    alone();
    if (p->trace != NULL)
        trace_end(status);
    if (p == initproc) {
        log_commit();
        /* A signal shows as 128 + its number, as shells report it. */
        sbi_exit(status % 256 != 0 ? 128 + status % 256 : status / 256 % 256);
    }
    for (word fd = 0; fd < NOFILE; fd++) {
        if (p->ofile[fd] != NULL)
            fdclose(p, fd);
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
        was_orphaned[i] = (word)(procs[i].state == ALIVE && procs[i].halted && orphaned(procs[i].pgid, procs[i].sid));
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
    /* Its thread is free, once another has the hart. */
    struct thread *t = mythread();
    reals_forget(t);
    t->reals = 0;
    p->threads = 0;
    t->state = UNUSED;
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

static void add_usage(struct usage *to, const struct usage *u) {
    to->minflt = to->minflt + u->minflt;
    to->majflt = to->majflt + u->majflt;
    to->reads = to->reads + u->reads;
    to->writes = to->writes + u->writes;
    to->waits = to->waits + u->waits;
    to->turns = to->turns + u->turns;
    to->calls = to->calls + u->calls;
}

/* The child has ended and was waited for: what it used counts for p. */
static void bury(struct proc *p, struct proc *c) {
    add_usage(&p->cused, &c->used);
    add_usage(&p->cused, &c->cused);
    p->ccpu = p->ccpu + c->cpu + c->ccpu;
    freeproc(c);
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
                bury(p, c);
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
        if (interrupted())
            return -ERESTART;
        sleep(p);
    }
}

#define P_ALL 0
#define P_PID 1
#define P_PGID 2
#define WEXITED 4
#define WNOWAIT 16777216

/* waitid: as wait4, for all that options names, with a siginfo_t as SIGCHLD has it at
   info. With WNOWAIT the news stay. */
word kwaitid(word type, word id, word info, word options) {
    struct proc *p = myproc();
    int how = (int)options;
    if (options < 0 || (how & ~(WNOHANG | WUNTRACED | WEXITED | WCONTINUED | WNOWAIT)) != 0
        || (how & (WUNTRACED | WEXITED | WCONTINUED)) == 0 || type < P_ALL || type > P_PGID
        || (type == P_PID && id <= 0) || (type == P_PGID && id < 0))
        return -EINVAL;
    word pid = type == P_ALL ? -1 : type == P_PID ? id : id == 0 ? -p->pgid : -id;
    for (;;) {
        word have = 0;
        for (word i = 0; i < NPROC; i++) {
            struct proc *c = &procs[i];
            if (c->parent != p || c->state == UNUSED || !meant(p, c, pid))
                continue;
            have = 1;
            word code = 0, status = 0;
            if (c->state == ZOMBIE && (how & WEXITED)) {
                code = c->xstate % 256 != 0 ? 2 : 1;
                status = code == 2 ? c->xstate % 256 : c->xstate / 256 % 256;
            } else if (c->stopped > 0 && (how & WUNTRACED)) {
                code = 5;
                status = c->stopped;
            } else if (c->stopped < 0 && (how & WCONTINUED)) {
                code = 6;
                status = 18;     /* SIGCONT */
            }
            if (code == 0)
                continue;
            word r = put_child(info, c, code, status);
            if (r < 0 || (how & WNOWAIT))
                return r;
            if (c->state == ZOMBIE)
                bury(p, c);
            else
                c->stopped = 0;
            return 0;
        }
        if (!have)
            return -ECHILD;
        if (how & WNOHANG)
            return put_child(info, NULL, 0, 0);
        if (interrupted())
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
    word n = p->cpu;
    for (word i = 0; i < hart_count(); i++) {
        struct hart *h = hart_at(i);
        if (h->thread != NULL && h->thread->proc == p)
            n = n + sbi_time() - h->mark;
    }
    return n;
}

/* The ticks that t has run, which does now. */
word thread_ticks(struct thread *t) {
    return t->cpu + sbi_time() - t->hart->mark;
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

/* The state of p as ps shows it: of its threads the one that is most awake. */
static char state_of(struct proc *p) {
    if (p->state == ZOMBIE)
        return 'Z';
    if (p->halted)
        return 'T';
    char state = 'S';
    for (word i = 0; i < thread_top; i++) {
        struct thread *t = &threads[i];
        if (t->state == UNUSED || t->proc != p)
            continue;
        if (t == disk_waiter)
            state = 'D';
        else if (t->state == RUNNABLE || t->state == RUNNING)
            return 'R';
    }
    return state;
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
    char line[400];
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
        line[k] = state_of(p);
        line[k + 1] = ' ';
        k = k + 2;
        k = put_field(line, k, milliseconds(p->born));
        k = put_field(line, k, milliseconds(proc_ticks(p)));
        k = put_field(line, k, p->space != NULL ? space_size(p->space) : 0);
        k = put_field(line, k, p->nice);
        k = put_field(line, k, p->hart);
        k = put_field(line, k, p->used.calls);
        k = put_field(line, k, p->used.minflt);
        k = put_field(line, k, p->used.majflt);
        k = put_field(line, k, p->used.reads);
        k = put_field(line, k, p->used.writes);
        k = put_field(line, k, p->used.waits);
        k = put_field(line, k, p->used.turns);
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
