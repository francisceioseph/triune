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
   an empty address space. Returns NULL if the table or memory is full. */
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
    p->root = uvmcreate();
    if (p->root == 0)
        return NULL;
    p->pid = nextpid;
    nextpid++;
    p->state = USED;
    p->killed = 0;
    p->xstate = 0;
    p->chan = NULL;
    p->parent = NULL;
    p->brk = 0;
    p->heap_base = 0;
    p->cwd = NULL;
    p->cwdpath[0] = '/';
    p->cwdpath[1] = 0;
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
    if (p->root != 0)
        uvmfree(p->root);
    p->root = 0;
    p->pid = 0;
    p->parent = NULL;
    p->state = UNUSED;
}

/* Where a new process starts, in the kernel: it returns to U through the
   trap frame that fork or exec prepared. The first process execs init. */
static void forkret(void) {
    struct proc *p = myproc();
    if (p == initproc && p->tf.epc == 0) {
        char *argv[2];
        char *envp[1];
        argv[0] = "/bin/init";
        argv[1] = NULL;
        envp[0] = NULL;
        p->cwd = namei("/");
        if (kexec("/bin/init", argv, 1, envp, 0) < 0)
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
            w_satp(satp_of(p->root));
            swtch(&scheduler_ctx, &p->ctx);
            current = NULL;
        }
        if (!found) {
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

word killed(struct proc *p) {
    return p->killed;
}

/* fork: a copy of the current process. Returns the child's pid to the
   parent; the child returns 0 from the same call. */
word kfork(void) {
    struct proc *p = myproc();
    struct proc *np = allocproc();
    if (np == NULL)
        return -EAGAIN;
    if (uvmcopy(p->root, np->root) < 0) {
        freeproc(np);
        return -ENOMEM;
    }
    np->brk = p->brk;
    np->heap_base = p->heap_base;
    np->tf = p->tf;
    np->tf.a0 = 0;
    for (word i = 0; i < NOFILE; i++) {
        if (p->ofile[i] != NULL)
            np->ofile[i] = filedup(p->ofile[i]);
    }
    np->cwd = idup(p->cwd);
    strncpy_k(np->cwdpath, p->cwdpath, MAXPATH);
    strncpy_k(np->name, p->name, 16);
    np->parent = p;
    np->state = RUNNABLE;
    return np->pid;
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
    reparent(p);
    wakeup(p->parent);
    p->xstate = status;
    p->state = ZOMBIE;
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
                    if (copyout(p->root, status_addr, octets, 4) < 0)
                        return -EFAULT;
                }
                freeproc(c);
                return cpid;
            }
        }
        if (!have)
            return -ECHILD;
        if (options == 1)
            return 0;
        if (p->killed)
            return -EINTR;
        sleep(p);
    }
}

/* kill: ends process pid with signal sig, when it next leaves the kernel. */
word kkill(word pid, word sig) {
    if (sig <= 0 || sig > 64)
        return -EINVAL;
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = &procs[i];
        if (p->pid == pid && p->state != UNUSED && p->state != ZOMBIE) {
            p->killed = sig;
            if (p->state == SLEEPING)
                p->state = RUNNABLE;
            return 0;
        }
    }
    return -ESRCH;
}
