/* signal.c: signals and process groups (ADR-0045), sessions and stopping
   (ADR-0088).

   A process has a set of pending signals, a word whose binary digit s − 1
   stands for signal s, 1 … 31, and so has each of its threads, for those sent
   to it alone. A thread also has a set of blocked ones. A pending signal acts
   when a thread that does not block it next returns to U: its handler runs
   there, or its default action, which ends the process, stops it or does
   nothing (ADR-0114). */
#include "kernel.h"

#define SIG_DFL 0
#define SIG_IGN 1
#define SIGHUP 1
#define SIGKILL 9
#define SIGSEGV 11
#define SIGPIPE 13
#define SIGALRM 14
#define SIGCHLD 17
#define SIGCONT 18
#define SIGSTOP 19
#define SIGTSTP 20
#define SIGTTIN 21
#define SIGTTOU 22
#define SIGURG 23
#define SIGWINCH 28
#define SA_NOCLDSTOP 1
#define SA_SIGINFO 4
#define SA_RESTART ((word)268435456)     /* 0x10000000 */
#define SA_RESTORER ((word)67108864)     /* 0x04000000 */
#define SA_ONSTACK ((word)134217728)     /* 0x08000000 */
#define SA_NODEFER ((word)1073741824)    /* 0x40000000 */
#define SA_RESETHAND ((word)2147483648)  /* 0x80000000 */
#define SI_USER 0                 /* si_code: from kill */
#define SI_KERNEL 128
#define SI_TKILL -6               /* from tgkill */
#define CLD_STOPPED 5
#define CLD_CONTINUED 6
#define SIGINFO 128               /* octets of a siginfo_t */
#define SS_ONSTACK 1
#define SS_DISABLE 2
#define MINSIGSTKSZ 2048
#define FRAME_MAGIC ((word)3812798742)   /* marks a frame that sigreturn may trust */
#define ALL_SIGNALS ((word)2147483647)   /* 2^31 − 1: signals 1 … 31 */

/* 2^(s − 1), the digit of signal s in a set. */
static const word bit[NSIG] = {
    0, 1, 2, 4, 8, 16, 32, 64,
    128, 256, 512, 1024, 2048, 4096, 8192, 16384,
    32768, 65536, 131072, 262144, 524288, 1048576, 2097152, 4194304,
    8388608, 16777216, 33554432, 67108864, 134217728, 268435456, 536870912, 1073741824,
};

static word has(word set, word s) {
    return set / bit[s] % 2;
}

static word with(word set, word s) {
    return has(set, s) ? set : set + bit[s];
}

static word without(word set, word s) {
    return has(set, s) ? set - bit[s] : set;
}

/* Whether a signal can be blocked or caught. */
static word catchable(word s) {
    return (word)(s != SIGKILL && s != SIGSTOP);
}

static word ignored_by_default(word s) {
    return (word)(s == SIGCHLD || s == SIGURG || s == SIGWINCH || s == SIGCONT);
}

static word stops_by_default(word s) {
    return (word)(s >= SIGSTOP && s <= SIGTTOU);
}

static word lives(struct proc *p) {
    return (word)(p->state != UNUSED && p->state != ZOMBIE);
}

/* Whether group pgid of session sid is orphaned: no process of it has a parent
   in another group of the session, which could continue it. The signals of the
   keyboard do not stop such a group. */
word orphaned(word pgid, word sid) {
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (lives(p) && p->pgid == pgid && p->parent != NULL && p->parent->sid == sid
            && p->parent->pgid != pgid)
            return 0;
    }
    return 1;
}

/* Whether s, delivered to p, would do something. The first process never
   stops. */
static word acts(struct proc *p, word s) {
    word h = p->sighandler[s];
    if (h == SIG_IGN)
        return 0;
    if (h == SIG_DFL && stops_by_default(s))
        return (word)(p->pid != 1 && (s == SIGSTOP || !orphaned(p->pgid, p->sid)));
    return (word)(h != SIG_DFL || !ignored_by_default(s));
}

/* Whether the current thread blocks s, or its process ignores it. */
word signal_refused(word s) {
    return (word)(myproc()->sighandler[s] == SIG_IGN || has(mythread()->sigblocked, s));
}

/* Whether t is to end, since another thread runs a program or ends them all. */
word signal_doomed(struct thread *t) {
    return (word)(t->proc->survivor != NULL && t->proc->survivor != t);
}

/* What waits for t: the signals sent to it or to its process. */
static struct sent *sent_to(struct thread *t, word s) {
    if (has(t->sent.pending, s))
        return &t->sent;
    return has(t->proc->sent.pending, s) ? &t->proc->sent : NULL;
}

/* Whether a signal waits that the current thread will act on, or its end: what
   makes a sleep return EINTR. */
word interrupted(void) {
    struct thread *t = mythread();
    if (signal_doomed(t))
        return 1;
    if (t->sent.pending == 0 && t->proc->sent.pending == 0)
        return 0;
    for (word s = 1; s < NSIG; s++) {
        if (sent_to(t, s) != NULL && (!has(t->sigblocked, s) || !catchable(s)) && acts(t->proc, s))
            return 1;
    }
    return 0;
}

/* Tells the parent of p that it stopped or goes on: status is the signal. */
static void tell_parent(struct proc *p, word code, word status) {
    if (p->parent == NULL)
        return;
    wakeup(p->parent);
    if ((int)p->parent->sigflags[SIGCHLD] & SA_NOCLDSTOP)
        return;
    signal_child(p, code, status);
}

/* Takes the signals from … to out of those that wait in p. */
static void take_back(struct proc *p, word from, word to) {
    for (word s = from; s <= to; s++) {
        p->sent.pending = without(p->sent.pending, s);
        for (word i = 0; i < thread_top; i++) {
            struct thread *t = thread_at(i);
            if (t->state != UNUSED && t->proc == p)
                t->sent.pending = without(t->sent.pending, s);
        }
    }
}

/* Lets the threads of p run that a signal stopped. */
static void go_on(struct proc *p) {
    for (word i = 0; i < thread_top; i++) {
        struct thread *t = thread_at(i);
        if (t->state == STOPPED && t->proc == p)
            make_ready(t);
    }
}

/* Whether s ends p. */
static word ends(struct proc *p, word s) {
    return (word)(!catchable(s) ? s == SIGKILL
                  : p->sighandler[s] == SIG_DFL && !stops_by_default(s) && !ignored_by_default(s)
                        && p->pid != 1);
}

/* Has t look at its signals, if it can take s. Returns 0 if it cannot. */
static word rouse(struct thread *t, word s) {
    if (has(t->sigblocked, s) && catchable(s) && !has(t->awaits, s))
        return 0;
    if (ends(t->proc, s))
        thread_hurry(t);
    if (t->state == SLEEPING || (t->state == STOPPED && s == SIGKILL))
        make_ready(t);
    else if (t->state == RUNNING)
        hart_poke(t);
    return 1;
}

/* Makes s pending in p, or only in thread to of it if that is not NULL, unless p
   ignores it, and wakes a thread that takes it: the current one, if it can.
   SIGCONT continues a stopped process even if p ignores or blocks it, and it and
   the signals that stop take each other away. */
static void send(struct proc *p, struct thread *to, word s, word code, word from, word user,
                 word value) {
    if (s == SIGCONT) {
        take_back(p, SIGSTOP, SIGTTOU);
        if (p->halted) {
            p->halted = 0;
            go_on(p);
            p->stopped = -1;
            tell_parent(p, CLD_CONTINUED, SIGCONT);
        }
    } else if (stops_by_default(s)) {
        take_back(p, SIGCONT, SIGCONT);
    }
    if (p->sighandler[s] == SIG_IGN && catchable(s))
        return;
    struct sent *sent = to != NULL ? &to->sent : &p->sent;
    if (!has(sent->pending, s)) {
        sent->pending = with(sent->pending, s);
        sent->code[s] = code;
        sent->from[s] = from;
        sent->user[s] = user;
        sent->value[s] = value;
    }
    if (to != NULL) {
        rouse(to, s);
        return;
    }
    struct thread *me = mythread();
    if (me != NULL && me->proc == p && rouse(me, s))
        return;
    for (word i = 0; i < thread_top; i++) {
        struct thread *t = thread_at(i);
        if (t->state != UNUSED && t->proc == p && t != me && rouse(t, s))
            return;
    }
}

/* Sends s from the kernel. */
void signal_send(struct proc *p, word s) {
    send(p, NULL, s, SI_KERNEL, 0, 0, 0);
}

/* Sends SIGCHLD to the parent of p, which code and status tell about. */
void signal_child(struct proc *p, word code, word status) {
    send(p->parent, NULL, SIGCHLD, code, p->pid, p->uid, status);
}

/* Sends s to every live process of group pgid; returns how many. */
word signal_group(word pgid, word s) {
    word n = 0;
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (lives(p) && p->pgid == pgid) {
            signal_send(p, s);
            n++;
        }
    }
    return n;
}

/* Sends s to process pid, if it lives. */
void signal_process(word pid, word s) {
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (lives(p) && p->pid == pid)
            signal_send(p, s);
    }
}

/* kill(pid, sig): pid > 0 a process, 0 the caller's group, −1 every
   process but init, −pgid a group. sig 0 only checks that there is one. It goes to those that the
   caller may signal, and fails if there is none. */
word kkill(word pid, word sig) {
    if (sig < 0 || sig >= NSIG)
        return -EINVAL;
    struct proc *me = myproc();
    word err = -ESRCH;
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (!lives(p))
            continue;
        word match;
        if (pid > 0)
            match = (word)(p->pid == pid);
        else if (pid == 0)
            match = (word)(p->pgid == me->pgid);
        else if (pid == -1)
            match = (word)(p->pid != 1);
        else
            match = (word)(p->pgid == -pid);
        if (!match)
            continue;
        /* A shell may continue its session's jobs, whoever they run as. */
        if (!may_signal(p) && !(sig == SIGCONT && p->sid == me->sid)) {
            if (err != 0)
                err = -EPERM;
            continue;
        }
        err = 0;
        if (sig != 0)
            send(p, NULL, sig, SI_USER, me->pid, me->uid, 0);
    }
    return err;
}

/* tgkill: sends s to thread tid of process pid, or with s 0 only checks. */
word signal_thread(word pid, word tid, word s) {
    if (s < 0 || s >= NSIG)
        return -EINVAL;
    struct proc *me = myproc();
    for (word i = 0; i < thread_top; i++) {
        struct thread *t = thread_at(i);
        if (t->state == UNUSED || t->tid != tid || t->proc->pid != pid || !lives(t->proc))
            continue;
        if (!may_signal(t->proc))
            return -EPERM;
        if (s != 0)
            send(t->proc, t, s, SI_TKILL, me->pid, me->uid, 0);
        return 0;
    }
    return -ESRCH;
}

/* A fault of t, which s stands for. Returns 1 if a handler takes it: it runs when
   t goes back to U, and once it returns, so does the instruction. A thread that
   blocks s, or whose process ignores it, cannot go on from the fault: returns 0,
   and the caller ends the process, as with no handler. */
word signal_fault(struct thread *t, word s, word address) {
    word h = t->proc->sighandler[s];
    if (h == SIG_DFL || h == SIG_IGN || has(t->sigblocked, s))
        return 0;
    t->sent.pending = with(t->sent.pending, s);
    t->sent.code[s] = 1;
    t->sent.from[s] = 0;
    t->sent.user[s] = 0;
    t->sent.value[s] = address;
    return 1;
}

/* Whether the current thread is to end, by SIGKILL or for another. */
word signal_killed(void) {
    return (word)(signal_doomed(mythread()) || has(myproc()->sent.pending, SIGKILL));
}

/* The state a new process starts with: no handlers, and nothing pending. */
void signal_reset(struct proc *p) {
    p->sent.pending = 0;
    p->alarm = 0;
    for (word s = 0; s < NSIG; s++) {
        p->sighandler[s] = SIG_DFL;
        p->sigflags[s] = 0;
        p->sigrestorer[s] = 0;
        p->sigmask[s] = 0;
    }
}

/* That of a new thread: nothing pending or blocked. */
void signal_begin(struct thread *t) {
    t->sent.pending = 0;
    t->sigblocked = 0;
    t->sigsuspended = 0;
    t->awaits = 0;
    t->altsize = 0;
}

/* fork: the child keeps the handlers, the blocked set and the stack for handlers
   of the thread that forks, the group and the session; it starts with no signal
   pending and no alarm. */
void signal_fork(struct thread *from, struct thread *to) {
    struct proc *p = from->proc;
    struct proc *np = to->proc;
    to->sigblocked = from->sigblocked;
    to->altstack = from->altstack;
    to->altsize = from->altsize;
    np->pgid = p->pgid;
    np->sid = p->sid;
    for (word s = 0; s < NSIG; s++) {
        np->sighandler[s] = p->sighandler[s];
        np->sigflags[s] = p->sigflags[s];
        np->sigrestorer[s] = p->sigrestorer[s];
        np->sigmask[s] = p->sigmask[s];
    }
}

/* exec: handlers go back to the default, since the program that set them
   is gone; ignored signals stay ignored. */
void signal_exec(struct proc *p) {
    mythread()->altsize = 0;
    p->ran = 1;
    for (word s = 0; s < NSIG; s++) {
        if (p->sighandler[s] != SIG_IGN)
            p->sighandler[s] = SIG_DFL;
        p->sigflags[s] = 0;
        p->sigrestorer[s] = 0;
        p->sigmask[s] = 0;
    }
}

/* What a handler's frame on the user stack holds: the registers to go
   back to and the blocked set before the handler. If reals is 1, the
   registers of real numbers are after it. */
struct sigframe {
    word magic;
    word blocked;
    word reals;
    struct trapframe tf;
};

#define FRAME_TRYTES ((word)sizeof(struct sigframe))
#define REAL_TRYTES (REALS * (word)sizeof(word))

/* Whether t runs on the stack that sigaltstack gave. */
static word on_altstack(struct thread *t) {
    return (word)(t->altsize > 0 && t->tf.sp > t->altstack && t->tf.sp <= t->altstack + t->altsize);
}

/* Whether signal_deliver may have something to do: mostly not. */
word signal_waits(struct thread *t) {
    struct proc *p = t->proc;
    return (word)(t->sent.pending != 0 || p->sent.pending != 0 || t->sigsuspended || t->again != 0
                  || p->halted || p->survivor != NULL);
}

/* The tick until which a call waits: deadline, or, if the call was started
   again after a stop, what it was the first time. */
word start_again(word deadline) {
    struct thread *t = mythread();
    if (!t->resumed)
        t->until = deadline;
    return t->until;
}

/* Goes back to the ECALL of the call that a signal woke. */
static void rewind(struct thread *t) {
    t->tf.epc = t->tf.epc - 3;
    t->tf.a0 = t->first;
}

/* Waits until the process goes on, if a signal stopped it, or is to end. */
static void stay(struct thread *t) {
    while (t->proc->halted && !signal_killed()) {
        t->state = STOPPED;
        sched();
    }
}

/* Stops p, by signal s, until SIGCONT or SIGKILL: each thread of it when it next
   returns to U. */
static void stop(struct proc *p, word s) {
    p->halted = 1;
    p->stopped = s;
    tell_parent(p, CLD_STOPPED, s);
    for (word i = 0; i < thread_top; i++) {
        struct thread *t = thread_at(i);
        if (t->state == RUNNING && t->proc == p && t != mythread())
            hart_poke(t);
    }
}

/* Writes n octets of v at dst, least significant first. */
static void put_value(tryte *dst, word v, word n) {
    for (word i = 0; i < n; i++) {
        dst[i] = (tryte)(v % 256);
        v = v / 256;
    }
}

/* Writes the siginfo_t of s, as sent says, at user address addr (os/interface.md
   §5). */
static word put_info(struct sent *sent, word addr, word s) {
    tryte o[SIGINFO];
    memset_t(o, 0, SIGINFO);
    put_value(o, s, 4);
    put_value(o + 8, sent->code[s], 4);
    put_value(o + 16, sent->from[s], 4);
    put_value(o + 20, sent->user[s], 4);
    if (s == SIGCHLD) {
        put_value(o + 24, sent->value[s], 4);
    } else {
        word a = sent->value[s];  /* an address may be negative */
        for (word i = 0; i < 8; i++) {
            word d = a % 256;
            if (d < 0)
                d = d + 256;
            o[32 + i] = (tryte)d;
            a = (a - d) / 256;
        }
    }
    return copyout(myproc()->space, addr, o, SIGINFO);
}

/* waitid: what happened to child c, as SIGCHLD tells it, at user address addr; or a
   record of zeros if c is NULL. */
word put_child(word addr, struct proc *c, word code, word status) {
    tryte o[SIGINFO];
    memset_t(o, 0, SIGINFO);
    if (addr == 0)
        return 0;
    if (c != NULL) {
        put_value(o, SIGCHLD, 4);
        put_value(o + 8, code, 4);
        put_value(o + 16, c->pid, 4);
        put_value(o + 20, c->uid, 4);
        put_value(o + 24, status, 4);
    }
    return copyout(myproc()->space, addr, o, SIGINFO) < 0 ? -EFAULT : 0;
}

/* Acts on the signals that t, the current thread, may take before it returns to U:
   ends the process, stops it, or starts the handler of one signal. */
void signal_deliver(struct thread *t) {
    struct proc *p = t->proc;
    stay(t);
    if (signal_doomed(t))
        thread_end(0);
    for (word s = 1; s < NSIG; s++) {
        struct sent *sent = sent_to(t, s);
        if (sent == NULL || (has(t->sigblocked, s) && catchable(s)))
            continue;
        sent->pending = without(sent->pending, s);
        word h = p->sighandler[s];
        if (!acts(p, s))
            continue;
        if (p->trace != NULL && p->followed)
            trace_signal(s, sent->from[s], (word)(h != SIG_DFL));
        if (h == SIG_DFL) {
            if (!stops_by_default(s))
                kexit(s);
            stop(p, s);
            stay(t);
            if (signal_doomed(t))
                thread_end(0);
            s = 0;                /* others may have come meanwhile */
            continue;
        }
        word flags = p->sigflags[s];
        if (t->again == ERESTART && flags / SA_RESTART % 2 == 1)
            rewind(t);
        t->again = 0;
        t->resumed = 0;
        struct sigframe f;
        f.magic = FRAME_MAGIC;
        f.blocked = t->sigsuspended ? t->sigsaved : t->sigblocked;
        f.tf = t->tf;
        word sp = t->tf.sp;
        if (t->altsize > 0 && p->sigflags[s] / SA_ONSTACK % 2 == 1 && !on_altstack(t))
            sp = t->altstack + t->altsize;
        word info = 0;
        if (flags / SA_SIGINFO % 2 == 1) {
            info = (sp - SIGINFO) / 24 * 24;
            sp = info;
            if (put_info(sent, info, s) < 0)
                kexit(SIGSEGV);
        }
        f.reals = t->reals;
        if (t->reals)
            reals_leave(t);
        sp = (sp - FRAME_TRYTES - t->reals * REAL_TRYTES) / 24 * 24;
        if (copyout(p->space, sp, (tryte *)&f, FRAME_TRYTES) < 0
            || (t->reals && copyout(p->space, sp + FRAME_TRYTES, (tryte *)t->real, REAL_TRYTES) < 0))
            kexit(SIGSEGV);
        t->tf.sp = sp;
        t->tf.epc = h;
        t->tf.ra = p->sigrestorer[s];
        t->tf.a0 = s;
        if (info != 0) {
            t->tf.a1 = info;
            t->tf.a2 = sp;
        }
        t->sigblocked = f.blocked;
        for (word m = 1; m < NSIG; m++) {
            if (has(p->sigmask[s], m) && catchable(m))
                t->sigblocked = with(t->sigblocked, m);
        }
        if (p->sigflags[s] / SA_NODEFER % 2 == 0)
            t->sigblocked = with(t->sigblocked, s);
        if (p->sigflags[s] / SA_RESETHAND % 2 == 1)
            p->sighandler[s] = SIG_DFL;
        t->sigsuspended = 0;
        return;
    }
    signal_resume();
    if (t->again != 0) {
        rewind(t);
        t->again = 0;
        t->resumed = 1;
    }
}

/* The set of signals in the 8 octets at user address addr: those of the
   first four, 1 … 31. Returns 0, or −EFAULT. */
static word fetch_set(word addr, word *set) {
    tryte o[8];
    if (copyin(myproc()->space, o, addr, 8) < 0)
        return -EFAULT;
    word v = 0;
    for (word i = 3; i >= 0; i--)
        v = v * 256 + (word)o[i];
    *set = v % (ALL_SIGNALS + 1);
    return 0;
}

static word put_set(word addr, word set) {
    tryte o[8];
    for (word i = 0; i < 8; i++) {
        o[i] = (tryte)(set % 256);
        set = set / 256;
    }
    if (copyout(myproc()->space, addr, o, 8) < 0)
        return -EFAULT;
    return 0;
}

/* Reads n octets at src as a number, least significant first. */
static word octets_value(const tryte *src, word n) {
    word v = 0;
    for (word i = n - 1; i >= 0; i--)
        v = v * 256 + (word)src[i];
    return v;
}

/* rt_sigaction(sig, act, oact, size): struct sigaction is 32 octets,
   the handler, the flags, the restorer and the mask, 8 each. A handler
   MUST come with SA_RESTORER and the function that calls rt_sigreturn. */
word sys_rt_sigaction(void) {
    struct proc *p = myproc();
    word s = arg(0);
    if (s <= 0 || s >= NSIG || arg(3) != 8)
        return -EINVAL;
    tryte a[32];
    if (arg(2) != 0) {
        memset_t(a, 0, 32);
        put_value(a, p->sighandler[s], 8);
        put_value(a + 8, p->sigflags[s], 8);
        put_value(a + 16, p->sigrestorer[s], 8);
        put_value(a + 24, p->sigmask[s], 8);
        if (copyout(p->space, arg(2), a, 32) < 0)
            return -EFAULT;
    }
    if (arg(1) == 0)
        return 0;
    if (!catchable(s))
        return -EINVAL;
    if (copyin(p->space, a, arg(1), 32) < 0)
        return -EFAULT;
    word h = octets_value(a, 6);
    word flags = octets_value(a + 8, 4);
    if (h != SIG_DFL && h != SIG_IGN && flags / SA_RESTORER % 2 == 0)
        return -EINVAL;
    word mask;
    if (fetch_set(arg(1) + 24, &mask) < 0)
        return -EFAULT;
    p->sighandler[s] = h;
    p->sigflags[s] = flags;
    p->sigrestorer[s] = octets_value(a + 16, 6);
    p->sigmask[s] = mask;
    if (h == SIG_IGN || (h == SIG_DFL && ignored_by_default(s)))
        take_back(p, s, s);
    return 0;
}

/* rt_sigprocmask(how, set, oldset, size): how 0 blocks set, 1 unblocks
   it, 2 makes it the blocked set. SIGKILL and SIGSTOP stay unblocked. */
word sys_rt_sigprocmask(void) {
    struct thread *t = mythread();
    if (arg(3) != 8)
        return -EINVAL;
    word old = t->sigblocked;
    if (arg(1) != 0) {
        word set;
        if (fetch_set(arg(1), &set) < 0)
            return -EFAULT;
        word how = arg(0);
        word next = old;
        for (word s = 1; s < NSIG; s++) {
            if (how == 2)
                next = has(set, s) ? with(next, s) : without(next, s);
            else if (how == 0 && has(set, s))
                next = with(next, s);
            else if (how == 1 && has(set, s))
                next = without(next, s);
            else if (how < 0 || how > 2)
                return -EINVAL;
        }
        t->sigblocked = without(without(next, SIGKILL), SIGSTOP);
    }
    if (arg(2) != 0)
        return put_set(arg(2), old);
    return 0;
}

/* Blocks the set at user address addr, of size octets, until a signal acts or
   signal_resume. Returns 0, or −errno. */
word signal_suspend(word addr, word size) {
    struct thread *t = mythread();
    if (size != 8)
        return -EINVAL;
    word set;
    if (fetch_set(addr, &set) < 0)
        return -EFAULT;
    t->sigsaved = t->sigblocked;
    t->sigsuspended = 1;
    t->sigblocked = without(without(set, SIGKILL), SIGSTOP);
    return 0;
}

/* The set of before signal_suspend comes back. */
void signal_resume(void) {
    struct thread *t = mythread();
    if (t->sigsuspended) {
        t->sigblocked = t->sigsaved;
        t->sigsuspended = 0;
    }
}

/* rt_sigsuspend(set, size): blocks set until a signal acts, then returns
   EINTR; the handler runs with the set, and the old one comes back. */
word sys_rt_sigsuspend(void) {
    word r = signal_suspend(arg(0), arg(1));
    if (r < 0)
        return r;
    while (!interrupted())
        sleep(&mythread()->sent);
    return -ERESTARTNOHAND;
}

/* rt_sigreturn: back from a handler, through the frame at sp. */
word sys_rt_sigreturn(void) {
    struct thread *t = mythread();
    struct space *space = t->proc->space;
    struct sigframe f;
    if (copyin(space, (tryte *)&f, t->tf.sp, FRAME_TRYTES) < 0 || f.magic != FRAME_MAGIC)
        kexit(SIGSEGV);
    reals_forget(t);
    /* A thread that had none before the handler has none again: they were 0. */
    t->reals = (word)(f.reals != 0);
    if (t->reals && copyin(space, (tryte *)t->real, t->tf.sp + FRAME_TRYTES, REAL_TRYTES) < 0)
        kexit(SIGSEGV);
    word ksp = t->tf.kernel_sp;
    t->tf = f.tf;
    t->tf.kernel_sp = ksp;
    t->sigblocked = without(without(f.blocked % (ALL_SIGNALS + 1), SIGKILL), SIGSTOP);
    return t->tf.a0;
}

/* No alarm is due before this tick; 0 if there is none at all. */
static word soonest;

/* setitimer(which, new, old): only ITIMER_REAL (0), and no interval. The
   alarm sends SIGALRM at the first tick of the timer after it is due. */
word sys_setitimer(void) {
    struct proc *p = myproc();
    if (arg(0) != 0)
        return -EINVAL;
    word freq = clock_frequency();
    word now = sbi_time();
    if (arg(2) != 0) {
        tryte o[32];
        memset_t(o, 0, 32);
        if (p->alarm > now) {
            word left = p->alarm - now;
            put_value(o + 16, left / freq, 8);
            put_value(o + 24, left % freq * (1000000 / freq), 8);
        }
        if (copyout(p->space, arg(2), o, 32) < 0)
            return -EFAULT;
    }
    if (arg(1) == 0)
        return 0;
    tryte n[32];
    if (copyin(p->space, n, arg(1), 32) < 0)
        return -EFAULT;
    if (octets_value(n, 8) != 0 || octets_value(n + 8, 8) != 0)
        return -EINVAL;
    word sec = octets_value(n + 16, 5);
    word usec = octets_value(n + 24, 4);
    if (usec >= 1000000 || sec > 3000000)
        return -EINVAL;
    p->alarm = 0;
    if (sec != 0 || usec != 0)
        p->alarm = now + sec * freq + (usec * freq + 999999) / 1000000;
    if (p->alarm != 0 && (soonest == 0 || p->alarm < soonest))
        soonest = p->alarm;
    return 0;
}

/* Sends SIGALRM to the processes whose alarm is due: the timer calls it. */
void signal_tick(void) {
    word now = sbi_time();
    if (soonest == 0 || soonest > now)
        return;
    soonest = 0;
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (p->alarm == 0 || !lives(p))
            continue;
        if (p->alarm <= now) {
            p->alarm = 0;
            signal_send(p, SIGALRM);
        } else if (soonest == 0 || p->alarm < soonest) {
            soonest = p->alarm;
        }
    }
}

/* Whether group pgid has a process in session sid. */
word group_in(word pgid, word sid) {
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (p->state != UNUSED && p->pgid == pgid && p->sid == sid)
            return 1;
    }
    return 0;
}

/* setpgid(pid, pgid): the caller or one of its children, 0 for the
   caller, joins group pgid of its session, 0 for its own id. A child that
   has run a program chooses for itself, and who leads a session stays. */
word sys_setpgid(void) {
    struct proc *me = myproc();
    word pid = arg(0) == 0 ? me->pid : arg(0);
    word pgid = arg(1) == 0 ? pid : arg(1);
    if (pgid < 0)
        return -EINVAL;
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (p->state == UNUSED || p->pid != pid)
            continue;             /* a child that ended counts until it is waited for */
        if (p != me && p->parent != me)
            return -ESRCH;
        if (p != me && p->ran)
            return -EACCES;
        if (p->sid != me->sid || p->sid == p->pid)
            return -EPERM;
        if (pgid != pid && !group_in(pgid, p->sid))
            return -EPERM;
        p->pgid = pgid;
        wakeup(p->parent);        /* it may wait for a group that is empty now */
        return 0;
    }
    return -ESRCH;
}

/* The process pid, which may have ended, 0 for the caller, or NULL. */
static struct proc *who(word pid) {
    if (pid == 0)
        return myproc();
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (p->state != UNUSED && p->pid == pid)
            return p;
    }
    return NULL;
}

/* getpgid(pid) and getsid(pid): the group and the session of pid, 0 for the
   caller. */
word sys_getpgid(void) {
    struct proc *p = who(arg(0));
    return p != NULL ? p->pgid : -ESRCH;
}

word sys_getsid(void) {
    struct proc *p = who(arg(0));
    return p != NULL ? p->sid : -ESRCH;
}

/* setsid: a new session and a new group, which the caller leads, with no
   terminal. */
word sys_setsid(void) {
    struct proc *p = myproc();
    for (word i = 0; i < NPROC; i++) {
        struct proc *q = proc_at(i);
        if (lives(q) && q->pgid == p->pid)
            return -EPERM;
    }
    p->sid = p->pid;
    p->pgid = p->pid;
    wakeup(p->parent);            /* it may wait for the group that p was in */
    return p->pid;
}

/* rt_sigpending(set, size): the signals that wait because they are blocked. */
word sys_rt_sigpending(void) {
    struct thread *t = mythread();
    if (arg(1) != 8)
        return -EINVAL;
    word set = 0;
    for (word s = 1; s < NSIG; s++) {
        if (sent_to(t, s) != NULL && has(t->sigblocked, s))
            set = with(set, s);
    }
    return put_set(arg(0), set);
}

/* rt_sigtimedwait(set, info, timeout, size): waits for a signal of set, which the
   caller blocks, and takes it: returns its number and writes its siginfo_t at info.
   Waits for ever if timeout is 0. */
word sys_rt_sigtimedwait(void) {
    struct thread *t = mythread();
    word set;
    if (arg(3) != 8)
        return -EINVAL;
    word r = fetch_set(arg(0), &set);
    if (r < 0)
        return r;
    word deadline = 0;
    if (arg(2) != 0) {
        word ticks;
        r = timespec_ticks(arg(2), &ticks, 0);
        if (r < 0)
            return r;
        deadline = sbi_time() + ticks;
    }
    for (;;) {
        for (word s = 1; s < NSIG; s++) {
            struct sent *sent = sent_to(t, s);
            if (sent == NULL || !has(set, s) || !catchable(s))
                continue;
            sent->pending = without(sent->pending, s);
            return arg(1) != 0 && put_info(sent, arg(1), s) < 0 ? -EFAULT : s;
        }
        if (interrupted())
            return -EINTR;
        if (deadline != 0 && sbi_time() >= deadline)
            return -EAGAIN;
        t->awaits = set;
        sleep_until(&t->sent, deadline);
        t->awaits = 0;
    }
}

/* Sends SIGPIPE to the calling thread, which writes to a pipe nobody reads. */
void signal_pipe(void) {
    struct thread *t = mythread();
    send(t->proc, t, SIGPIPE, SI_KERNEL, 0, 0, 0);
}

/* sigaltstack(new, old): the stack for handlers with SA_ONSTACK. A stack_t is
   16 octets: the address (8), the flags (4) and the size (4). */
word sys_sigaltstack(void) {
    struct thread *t = mythread();
    struct space *space = t->proc->space;
    word on = on_altstack(t);
    tryte o[16];
    tryte n[16];
    /* The new one is read before the old one is written: they may overlap. */
    if (arg(0) != 0 && copyin(space, n, arg(0), 16) < 0)
        return -EFAULT;
    if (arg(1) != 0) {
        memset_t(o, 0, 16);
        if (t->altsize > 0)
            put_value(o, t->altstack, 8);
        put_value(o + 8, t->altsize == 0 ? SS_DISABLE : on ? SS_ONSTACK : 0, 4);
        put_value(o + 12, t->altsize, 4);
        if (copyout(space, arg(1), o, 16) < 0)
            return -EFAULT;
    }
    if (arg(0) == 0)
        return 0;
    if (on)
        return -EPERM;
    word flags = octets_value(n + 8, 4);
    if (flags == SS_DISABLE) {
        t->altsize = 0;
        return 0;
    }
    if (flags != 0)
        return -EINVAL;
    word size = octets_value(n + 12, 4);
    if (size < MINSIGSTKSZ)
        return -ENOMEM;
    t->altstack = octets_value(n, 6);
    t->altsize = size;
    return 0;
}
