/* signal.c: signals and process groups (ADR-0045), sessions and stopping
   (ADR-0088).

   A process has a set of pending signals and a set of blocked ones, each
   a word whose binary digit s − 1 stands for signal s, 1 … 31. A signal
   sent to a process is made pending; it acts when the process next
   returns to U and does not block it: its handler runs, or its default
   action, which ends the process, stops it or does nothing. */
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
#define CLD_STOPPED 5
#define CLD_CONTINUED 6
#define SIGINFO 128               /* octets of a siginfo_t */
#define SS_ONSTACK 1
#define SS_DISABLE 2
#define MINSIGSTKSZ 2048
#define FRAME_MAGIC ((word)3812798742)   /* marks a frame that sigreturn may trust */
#define ALL_SIGNALS ((word)2147483647)   /* 2^31 − 1: signals 1 … 31 */

/* 2^(s − 1), the digit of signal s in a set. */
static word bit(word s) {
    word b = 1;
    for (word i = 1; i < s; i++)
        b = b * 2;
    return b;
}

static word has(word set, word s) {
    return set / bit(s) % 2;
}

static word with(word set, word s) {
    return has(set, s) ? set : set + bit(s);
}

static word without(word set, word s) {
    return has(set, s) ? set - bit(s) : set;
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

/* Whether p blocks or ignores s. */
word signal_refused(struct proc *p, word s) {
    return (word)(p->sighandler[s] == SIG_IGN || has(p->sigblocked, s));
}

/* Whether a signal waits that p will act on: what makes a sleep return
   EINTR. */
word interrupted(struct proc *p) {
    if (p->sigpending == 0)
        return 0;
    for (word s = 1; s < NSIG; s++) {
        if (has(p->sigpending, s) && (!has(p->sigblocked, s) || !catchable(s)) && acts(p, s))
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

/* Whether s ends p. */
static word ends(struct proc *p, word s) {
    return (word)(!catchable(s) ? s == SIGKILL
                  : p->sighandler[s] == SIG_DFL && !stops_by_default(s) && !ignored_by_default(s)
                        && p->pid != 1);
}

/* Makes s pending in p, unless p ignores it, and wakes p if it sleeps. SIGCONT
   continues a stopped process even if p ignores or blocks it, and it and the
   signals that stop take each other away. */
static void send(struct proc *p, word s, word code, word from, word user, word value) {
    if (s == SIGCONT) {
        for (word t = SIGSTOP; t <= SIGTTOU; t++)
            p->sigpending = without(p->sigpending, t);
        if (p->state == STOPPED) {
            make_ready(p);
            p->stopped = -1;
            tell_parent(p, CLD_CONTINUED, SIGCONT);
        }
    } else if (stops_by_default(s)) {
        p->sigpending = without(p->sigpending, SIGCONT);
    }
    if (p->sighandler[s] == SIG_IGN && catchable(s))
        return;
    if (!has(p->sigpending, s)) {
        p->sigpending = with(p->sigpending, s);
        p->sigcode[s] = code;
        p->sigfrom[s] = from;
        p->siguser[s] = user;
        p->sigvalue[s] = value;
    }
    if (ends(p, s) && (!has(p->sigblocked, s) || !catchable(s)))
        proc_hurry(p);
    if (p->state == SLEEPING || (p->state == STOPPED && s == SIGKILL))
        make_ready(p);
    else if (p->state == RUNNING)
        hart_poke(p);
}

/* Sends s from the kernel. */
void signal_send(struct proc *p, word s) {
    send(p, s, SI_KERNEL, 0, 0, 0);
}

/* Sends SIGCHLD to the parent of p, which code and status tell about. */
void signal_child(struct proc *p, word code, word status) {
    send(p->parent, SIGCHLD, code, p->pid, p->uid, status);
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
            send(p, sig, SI_USER, me->pid, me->uid, 0);
    }
    return err;
}

/* A fault of p, which s stands for. Returns 1 if a handler of p takes it:
   it runs when p goes back to U, and once it returns, so does the
   instruction. A process that blocks or ignores s cannot go on from the
   fault: returns 0, and the caller ends it, as with no handler. */
word signal_fault(struct proc *p, word s, word address) {
    word h = p->sighandler[s];
    if (h == SIG_DFL || h == SIG_IGN || has(p->sigblocked, s))
        return 0;
    p->sigpending = with(p->sigpending, s);
    p->sigcode[s] = 1;
    p->sigfrom[s] = 0;
    p->siguser[s] = 0;
    p->sigvalue[s] = address;
    return 1;
}

/* Whether SIGKILL waits to end p. */
word signal_killed(struct proc *p) {
    return has(p->sigpending, SIGKILL);
}

/* The state a new process starts with: no handlers, nothing pending or
   blocked. */
void signal_reset(struct proc *p) {
    p->sigpending = 0;
    p->sigblocked = 0;
    p->sigsuspended = 0;
    p->alarm = 0;
    p->altsize = 0;
    for (word s = 0; s < NSIG; s++) {
        p->sighandler[s] = SIG_DFL;
        p->sigflags[s] = 0;
        p->sigrestorer[s] = 0;
        p->sigmask[s] = 0;
    }
}

/* fork: the child keeps the handlers, the blocked set, the group and the
   session; it starts with no signal pending and no alarm. */
void signal_fork(struct proc *from, struct proc *to) {
    signal_reset(to);
    to->sigblocked = from->sigblocked;
    to->pgid = from->pgid;
    to->sid = from->sid;
    to->ran = 0;
    to->stopped = 0;
    to->again = 0;
    to->resumed = 0;
    to->altstack = from->altstack;
    to->altsize = from->altsize;
    for (word s = 0; s < NSIG; s++) {
        to->sighandler[s] = from->sighandler[s];
        to->sigflags[s] = from->sigflags[s];
        to->sigrestorer[s] = from->sigrestorer[s];
        to->sigmask[s] = from->sigmask[s];
    }
}

/* exec: handlers go back to the default, since the program that set them
   is gone; ignored signals stay ignored. */
void signal_exec(struct proc *p) {
    p->altsize = 0;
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

/* Whether p runs on the stack that sigaltstack gave. */
static word on_altstack(struct proc *p) {
    return (word)(p->altsize > 0 && p->tf.sp > p->altstack && p->tf.sp <= p->altstack + p->altsize);
}

/* Whether signal_deliver may have something to do: mostly not. */
word signal_waits(struct proc *p) {
    return (word)(p->sigpending != 0 || p->sigsuspended || p->again != 0);
}

/* The tick until which a call waits: deadline, or, if the call was started
   again after a stop, what it was the first time. */
word start_again(struct proc *p, word deadline) {
    if (!p->resumed)
        p->until = deadline;
    return p->until;
}

/* Goes back to the ECALL of the call that a signal woke. */
static void rewind(struct proc *p) {
    p->tf.epc = p->tf.epc - 3;
    p->tf.a0 = p->first;
}

/* Stops p, by signal s, until SIGCONT or SIGKILL. */
static void stop(struct proc *p, word s) {
    p->state = STOPPED;
    p->stopped = s;
    tell_parent(p, CLD_STOPPED, s);
    sched();
}

/* Writes n octets of v at dst, least significant first. */
static void put_value(tryte *dst, word v, word n) {
    for (word i = 0; i < n; i++) {
        dst[i] = (tryte)(v % 256);
        v = v / 256;
    }
}

/* Writes the siginfo_t of s at user address addr (os/interface.md §5). */
static word put_info(struct proc *p, word addr, word s) {
    tryte o[SIGINFO];
    memset_t(o, 0, SIGINFO);
    put_value(o, s, 4);
    put_value(o + 8, p->sigcode[s], 4);
    put_value(o + 16, p->sigfrom[s], 4);
    put_value(o + 20, p->siguser[s], 4);
    if (s == SIGCHLD) {
        put_value(o + 24, p->sigvalue[s], 4);
    } else {
        word a = p->sigvalue[s];  /* an address may be negative */
        for (word i = 0; i < 8; i++) {
            word d = a % 256;
            if (d < 0)
                d = d + 256;
            o[32 + i] = (tryte)d;
            a = (a - d) / 256;
        }
    }
    return copyout(p->space, addr, o, SIGINFO);
}

/* Acts on the signals p may take, before it returns to U: ends it, stops it,
   or starts the handler of one signal. */
void signal_deliver(struct proc *p) {
    for (word s = 1; s < NSIG; s++) {
        if (!has(p->sigpending, s) || (has(p->sigblocked, s) && catchable(s)))
            continue;
        p->sigpending = without(p->sigpending, s);
        word h = p->sighandler[s];
        if (!acts(p, s))
            continue;
        if (h == SIG_DFL) {
            if (!stops_by_default(s))
                kexit(s);
            stop(p, s);
            s = 0;                /* others may have come meanwhile */
            continue;
        }
        word flags = p->sigflags[s];
        if (p->again == ERESTART && flags / SA_RESTART % 2 == 1)
            rewind(p);
        p->again = 0;
        p->resumed = 0;
        struct sigframe f;
        f.magic = FRAME_MAGIC;
        f.blocked = p->sigsuspended ? p->sigsaved : p->sigblocked;
        f.tf = p->tf;
        word sp = p->tf.sp;
        if (p->altsize > 0 && p->sigflags[s] / SA_ONSTACK % 2 == 1 && !on_altstack(p))
            sp = p->altstack + p->altsize;
        word info = 0;
        if (flags / SA_SIGINFO % 2 == 1) {
            info = (sp - SIGINFO) / 24 * 24;
            sp = info;
            if (put_info(p, info, s) < 0)
                kexit(SIGSEGV);
        }
        f.reals = p->reals;
        if (p->reals)
            reals_leave(p);
        sp = (sp - FRAME_TRYTES - p->reals * REAL_TRYTES) / 24 * 24;
        if (copyout(p->space, sp, (tryte *)&f, FRAME_TRYTES) < 0
            || (p->reals && copyout(p->space, sp + FRAME_TRYTES, (tryte *)p->real, REAL_TRYTES) < 0))
            kexit(SIGSEGV);
        p->tf.sp = sp;
        p->tf.epc = h;
        p->tf.ra = p->sigrestorer[s];
        p->tf.a0 = s;
        if (info != 0) {
            p->tf.a1 = info;
            p->tf.a2 = sp;
        }
        p->sigblocked = f.blocked;
        for (word t = 1; t < NSIG; t++) {
            if (has(p->sigmask[s], t) && catchable(t))
                p->sigblocked = with(p->sigblocked, t);
        }
        if (p->sigflags[s] / SA_NODEFER % 2 == 0)
            p->sigblocked = with(p->sigblocked, s);
        if (p->sigflags[s] / SA_RESETHAND % 2 == 1)
            p->sighandler[s] = SIG_DFL;
        p->sigsuspended = 0;
        return;
    }
    signal_resume();
    if (p->again != 0) {
        rewind(p);
        p->again = 0;
        p->resumed = 1;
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
        p->sigpending = without(p->sigpending, s);
    return 0;
}

/* rt_sigprocmask(how, set, oldset, size): how 0 blocks set, 1 unblocks
   it, 2 makes it the blocked set. SIGKILL and SIGSTOP stay unblocked. */
word sys_rt_sigprocmask(void) {
    struct proc *p = myproc();
    if (arg(3) != 8)
        return -EINVAL;
    word old = p->sigblocked;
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
        p->sigblocked = without(without(next, SIGKILL), SIGSTOP);
    }
    if (arg(2) != 0)
        return put_set(arg(2), old);
    return 0;
}

/* Blocks the set at user address addr, of size octets, until a signal acts or
   signal_resume. Returns 0, or −errno. */
word signal_suspend(word addr, word size) {
    struct proc *p = myproc();
    if (size != 8)
        return -EINVAL;
    word set;
    if (fetch_set(addr, &set) < 0)
        return -EFAULT;
    p->sigsaved = p->sigblocked;
    p->sigsuspended = 1;
    p->sigblocked = without(without(set, SIGKILL), SIGSTOP);
    return 0;
}

/* The set of before signal_suspend comes back. */
void signal_resume(void) {
    struct proc *p = myproc();
    if (p->sigsuspended) {
        p->sigblocked = p->sigsaved;
        p->sigsuspended = 0;
    }
}

/* rt_sigsuspend(set, size): blocks set until a signal acts, then returns
   EINTR; the handler runs with the set, and the old one comes back. */
word sys_rt_sigsuspend(void) {
    word r = signal_suspend(arg(0), arg(1));
    if (r < 0)
        return r;
    struct proc *p = myproc();
    while (!interrupted(p))
        sleep(&p->sigpending);
    return -ERESTARTNOHAND;
}

/* rt_sigreturn: back from a handler, through the frame at sp. */
word sys_rt_sigreturn(void) {
    struct proc *p = myproc();
    struct sigframe f;
    if (copyin(p->space, (tryte *)&f, p->tf.sp, FRAME_TRYTES) < 0 || f.magic != FRAME_MAGIC)
        kexit(SIGSEGV);
    reals_forget(p);
    /* A process that had none before the handler has none again: they were 0. */
    p->reals = (word)(f.reals != 0);
    if (p->reals && copyin(p->space, (tryte *)p->real, p->tf.sp + FRAME_TRYTES, REAL_TRYTES) < 0)
        kexit(SIGSEGV);
    word ksp = p->tf.kernel_sp;
    p->tf = f.tf;
    p->tf.kernel_sp = ksp;
    p->sigblocked = without(without(f.blocked % (ALL_SIGNALS + 1), SIGKILL), SIGSTOP);
    return p->tf.a0;
}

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
    return 0;
}

/* Sends SIGALRM to the processes whose alarm is due: the timer calls it. */
void signal_tick(void) {
    word now = sbi_time();
    for (word i = 0; i < proc_top; i++) {
        struct proc *p = proc_at(i);
        if (p->alarm != 0 && p->alarm <= now && lives(p)) {
            p->alarm = 0;
            signal_send(p, SIGALRM);
        }
    }
}

/* Whether group pgid has a process in session sid. */
word group_in(word pgid, word sid) {
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (lives(p) && p->pgid == pgid && p->sid == sid)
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
        if (!lives(p) || p->pid != pid)
            continue;
        if (p != me && p->parent != me)
            return -ESRCH;
        if (p != me && p->ran)
            return -EACCES;
        if (p->sid != me->sid || p->sid == p->pid)
            return -EPERM;
        if (pgid != pid && !group_in(pgid, p->sid))
            return -EPERM;
        p->pgid = pgid;
        return 0;
    }
    return -ESRCH;
}

/* The live process pid, 0 for the caller, or NULL. */
static struct proc *who(word pid) {
    if (pid == 0)
        return myproc();
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (lives(p) && p->pid == pid)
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
    return p->pid;
}

/* rt_sigpending(set, size): the signals that wait because they are blocked. */
word sys_rt_sigpending(void) {
    struct proc *p = myproc();
    if (arg(1) != 8)
        return -EINVAL;
    word set = 0;
    for (word s = 1; s < NSIG; s++) {
        if (has(p->sigpending, s) && has(p->sigblocked, s))
            set = with(set, s);
    }
    return put_set(arg(0), set);
}

/* Sends SIGPIPE to the caller, which writes to a pipe nobody reads. */
void signal_pipe(void) {
    signal_send(myproc(), SIGPIPE);
}

/* sigaltstack(new, old): the stack for handlers with SA_ONSTACK. A stack_t is
   16 octets: the address (8), the flags (4) and the size (4). */
word sys_sigaltstack(void) {
    struct proc *p = myproc();
    word on = on_altstack(p);
    tryte o[16];
    tryte n[16];
    /* The new one is read before the old one is written: they may overlap. */
    if (arg(0) != 0 && copyin(p->space, n, arg(0), 16) < 0)
        return -EFAULT;
    if (arg(1) != 0) {
        memset_t(o, 0, 16);
        if (p->altsize > 0)
            put_value(o, p->altstack, 8);
        put_value(o + 8, p->altsize == 0 ? SS_DISABLE : on ? SS_ONSTACK : 0, 4);
        put_value(o + 12, p->altsize, 4);
        if (copyout(p->space, arg(1), o, 16) < 0)
            return -EFAULT;
    }
    if (arg(0) == 0)
        return 0;
    if (on)
        return -EPERM;
    word flags = octets_value(n + 8, 4);
    if (flags == SS_DISABLE) {
        p->altsize = 0;
        return 0;
    }
    if (flags != 0)
        return -EINVAL;
    word size = octets_value(n + 12, 4);
    if (size < MINSIGSTKSZ)
        return -ENOMEM;
    p->altstack = octets_value(n, 6);
    p->altsize = size;
    return 0;
}
