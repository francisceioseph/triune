/* proc.c: processes, the scheduler, sleep and wakeup, fork, exit, wait
   and kill.

   The kernel is not preemptive: it runs with interrupts off and gives up
   the processor only in sleep, yield and exit. So sleep needs no lock: a
   wakeup cannot slip in between testing a condition and sleeping on it. */
#include "kernel.h"

static struct proc procs[NPROC];
static char kstacks[NPROC * KSTACK];
static struct proc *current;
static struct context scheduler_ctx;
static word nextpid = 1;
static struct proc *initproc;

struct proc *myproc(void) {
    return current;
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
    p->space = NULL;
    p->minflt = 0;
    p->majflt = 0;
    p->cminflt = 0;
    p->borrows = 0;
    p->cmajflt = 0;
    p->pid = nextpid;
    nextpid++;
    p->state = USED;
    p->pgid = 0;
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
        p->cwd = namei("/", 1, &err);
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
    strncpy_k(p->name, "init", 16);
    p->state = RUNNABLE;
}

/* Runs the runnable processes in turn, forever. With none, it waits for an
   interrupt with interrupts on: only here does the kernel take one. */
_Noreturn void scheduler(void) {
    for (;;) {
        word found = 0;
        for (word i = 0; i < NPROC; i++) {
            struct proc *p = &procs[i];
            if (p->state != RUNNABLE)
                continue;
            found = 1;
            p->state = RUNNING;
            current = p;
            w_satp(p->space != NULL ? satp_of(p->space->root) : kvm_satp());
            swtch(&scheduler_ctx, &p->ctx);
            current = NULL;
        }
        if (!found) {
            log_commit();         /* an error waits for fsync */
            intr_on();
            wfi();
            intr_off();
        }
    }
}

/* Returns to the scheduler. The caller has changed the process's state. */
void sched(void) {
    struct proc *p = myproc();
    swtch(&p->ctx, &scheduler_ctx);
}

void yield(void) {
    myproc()->state = RUNNABLE;
    sched();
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
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = &procs[i];
        if (p->state == SLEEPING && p->chan == chan)
            p->state = RUNNABLE;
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
    if (stack != 0)
        np->tf.sp = stack;
    for (word i = 0; i < NOFILE; i++) {
        if (p->ofile[i] != NULL)
            np->ofile[i] = filedup(p->ofile[i]);
    }
    np->cwd = idup(p->cwd);
    strncpy_k(np->name, p->name, 16);
    np->parent = p;
    signal_fork(p, np);
    cred_fork(p, np);
    np->state = RUNNABLE;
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
    w_satp(kvm_satp());
    space_put(p->space);
    p->space = NULL;
    give_back(p);
    reparent(p);
    wakeup(p->parent);
    p->xstate = status;
    p->state = ZOMBIE;
    if (p->parent != NULL)
        signal_send(p->parent, 17);   /* SIGCHLD, which does nothing by default */
    sched();
    panic("zombie exit");
}

/* wait4: waits for child pid (or any child if pid is −1) to end, writes
   its status as a 4-octet int to status_addr if not 0, and returns its pid.
   With WNOHANG (1) in options, returns 0 if none has ended yet. */
word kwait(word pid, word status_addr, word options) {
    struct proc *p = myproc();
    for (;;) {
        word have = 0;
        for (word i = 0; i < NPROC; i++) {
            struct proc *c = &procs[i];
            if (c->parent != p || c->state == UNUSED)
                continue;
            if (pid != -1 && c->pid != pid)
                continue;
            have = 1;
            if (c->state == ZOMBIE) {
                word cpid = c->pid;
                if (status_addr != 0) {
                    tryte octets[4];
                    word s = c->xstate;
                    for (word k = 0; k < 4; k++) {
                        octets[k] = (tryte)(s % 256);
                        s = s / 256;
                    }
                    if (copyout(p->space, status_addr, octets, 4) < 0)
                        return -EFAULT;
                }
                p->cminflt = p->cminflt + c->minflt + c->cminflt;
                p->cmajflt = p->cmajflt + c->majflt + c->cmajflt;
                freeproc(c);
                return cpid;
            }
        }
        if (!have)
            return -ECHILD;
        if (options == 1)
            return 0;
        if (interrupted(p))
            return -EINTR;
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
