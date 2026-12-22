/* signal.c: signals and process groups (ADR-0045).

   A process has a set of pending signals and a set of blocked ones, each
   a word whose binary digit s − 1 stands for signal s, 1 … 31. A signal
   sent to a process is made pending; it acts when the process next
   returns to U and does not block it: its handler runs, or its default
   action, which ends the process or does nothing. */
#include "kernel.h"

#define SIG_DFL 0
#define SIG_IGN 1
#define SIGINT 2
#define SIGQUIT 3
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
#define SA_RESTORER ((word)67108864)     /* 0x04000000 */
#define SA_ONSTACK ((word)134217728)     /* 0x08000000 */
#define SA_NODEFER ((word)1073741824)    /* 0x40000000 */
#define SA_RESETHAND ((word)2147483648)  /* 0x80000000 */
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

/* Whether the default action of s is to do nothing. There is no job
   control, so the signals that would stop or continue a process do
   nothing too. */
static word ignored_by_default(word s) {
    return (word)(s == SIGCHLD || s == SIGURG || s == SIGWINCH || s == SIGCONT || s == SIGTSTP
                  || s == SIGTTIN || s == SIGTTOU || s == SIGSTOP);
}

/* Whether s, delivered to p, would do something. */
static word acts(struct proc *p, word s) {
    word h = p->sighandler[s];
    if (h == SIG_IGN)
        return 0;
    return (word)(h != SIG_DFL || !ignored_by_default(s));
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

/* Makes s pending in p, unless p ignores it, and wakes p if it sleeps. */
void signal_send(struct proc *p, word s) {
    if (p->sighandler[s] == SIG_IGN && catchable(s))
        return;
    p->sigpending = with(p->sigpending, s);
    if (p->state == SLEEPING)
        p->state = RUNNABLE;
}

/* Sends s to every live process of group pgid; returns how many. */
word signal_group(word pgid, word s) {
    word n = 0;
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (p->state != UNUSED && p->state != ZOMBIE && p->pgid == pgid) {
            signal_send(p, s);
            n++;
        }
    }
    return n;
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
        if (p->state == UNUSED || p->state == ZOMBIE)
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
        if (!may_signal(p)) {
            if (err != 0)
                err = -EPERM;
            continue;
        }
        err = 0;
        if (sig != 0)
            signal_send(p, sig);
    }
    return err;
}

/* A fault of p, which s stands for. Returns 1 if a handler of p takes it:
   it runs when p goes back to U, and once it returns, so does the
   instruction. A process that blocks or ignores s cannot go on from the
   fault: returns 0, and the caller ends it, as with no handler. */
word signal_fault(struct proc *p, word s) {
    word h = p->sighandler[s];
    if (h == SIG_DFL || h == SIG_IGN || has(p->sigblocked, s))
        return 0;
    p->sigpending = with(p->sigpending, s);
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

/* fork: the child keeps the handlers, the blocked set and the group; it
   starts with no signal pending and no alarm. */
void signal_fork(struct proc *from, struct proc *to) {
    signal_reset(to);
    to->sigblocked = from->sigblocked;
    to->pgid = from->pgid;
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
    for (word s = 0; s < NSIG; s++) {
        if (p->sighandler[s] != SIG_IGN)
            p->sighandler[s] = SIG_DFL;
        p->sigflags[s] = 0;
        p->sigrestorer[s] = 0;
        p->sigmask[s] = 0;
    }
}

/* What a handler's frame on the user stack holds: the registers to go
   back to and the blocked set before the handler. */
struct sigframe {
    word magic;
    word blocked;
    struct trapframe tf;
};

#define FRAME_TRYTES ((word)sizeof(struct sigframe))

/* Whether p runs on the stack that sigaltstack gave. */
static word on_altstack(struct proc *p) {
    return (word)(p->altsize > 0 && p->tf.sp > p->altstack && p->tf.sp <= p->altstack + p->altsize);
}

/* Whether signal_deliver may have something to do: mostly not. */
word signal_waits(struct proc *p) {
    return (word)(p->sigpending != 0 || p->sigsuspended);
}

/* Acts on the signals p may take, before it returns to U: ends it, or
   starts the handler of one signal. */
void signal_deliver(struct proc *p) {
    for (word s = 1; s < NSIG; s++) {
        if (!has(p->sigpending, s) || (has(p->sigblocked, s) && catchable(s)))
            continue;
        p->sigpending = without(p->sigpending, s);
        word h = p->sighandler[s];
        if (!catchable(s))
            h = SIG_DFL;
        if (h == SIG_IGN)
            continue;
        if (h == SIG_DFL) {
            if (ignored_by_default(s))
                continue;
            kexit(s);
        }
        struct sigframe f;
        f.magic = FRAME_MAGIC;
        f.blocked = p->sigsuspended ? p->sigsaved : p->sigblocked;
        f.tf = p->tf;
        word sp = p->tf.sp;
        if (p->altsize > 0 && p->sigflags[s] / SA_ONSTACK % 2 == 1 && !on_altstack(p))
            sp = p->altstack + p->altsize;
        sp = (sp - FRAME_TRYTES) / 24 * 24;
        if (copyout(p->space, sp, (tryte *)&f, FRAME_TRYTES) < 0)
            kexit(SIGSEGV);
        p->tf.sp = sp;
        p->tf.epc = h;
        p->tf.ra = p->sigrestorer[s];
        p->tf.a0 = s;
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
    if (p->sigsuspended) {
        p->sigblocked = p->sigsaved;
        p->sigsuspended = 0;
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

static void put_value(tryte *dst, word v, word n) {
    for (word i = 0; i < n; i++) {
        dst[i] = (tryte)(v % 256);
        v = v / 256;
    }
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

/* rt_sigsuspend(set, size): blocks set until a signal acts, then returns
   EINTR; the handler runs with the set, and the old one comes back. */
word sys_rt_sigsuspend(void) {
    struct proc *p = myproc();
    if (arg(1) != 8)
        return -EINVAL;
    word set;
    if (fetch_set(arg(0), &set) < 0)
        return -EFAULT;
    p->sigsaved = p->sigblocked;
    p->sigsuspended = 1;
    p->sigblocked = without(without(set, SIGKILL), SIGSTOP);
    while (!interrupted(p))
        sleep(&p->sigpending);
    return -EINTR;
}

/* rt_sigreturn: back from a handler, through the frame at sp. */
word sys_rt_sigreturn(void) {
    struct proc *p = myproc();
    struct sigframe f;
    if (copyin(p->space, (tryte *)&f, p->tf.sp, FRAME_TRYTES) < 0 || f.magic != FRAME_MAGIC)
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
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (p->state != UNUSED && p->state != ZOMBIE && p->alarm != 0 && p->alarm <= now) {
            p->alarm = 0;
            signal_send(p, SIGALRM);
        }
    }
}

/* setpgid(pid, pgid): the caller or one of its children, 0 for the
   caller, joins group pgid, 0 for its own id. */
word sys_setpgid(void) {
    struct proc *me = myproc();
    word pid = arg(0) == 0 ? me->pid : arg(0);
    word pgid = arg(1) == 0 ? pid : arg(1);
    if (pgid < 0)
        return -EINVAL;
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (p->state == UNUSED || p->pid != pid)
            continue;
        if (p != me && p->parent != me)
            return -ESRCH;
        if (pgid != pid) {
            word exists = 0;
            for (word k = 0; k < NPROC; k++) {
                struct proc *q = proc_at(k);
                if (q->state != UNUSED && q->state != ZOMBIE && q->pgid == pgid)
                    exists = 1;
            }
            if (!exists)
                return -EPERM;
        }
        p->pgid = pgid;
        return 0;
    }
    return -ESRCH;
}

/* getpgid(pid): the group of pid, 0 for the caller. */
word sys_getpgid(void) {
    if (arg(0) == 0)
        return myproc()->pgid;
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (p->state != UNUSED && p->state != ZOMBIE && p->pid == arg(0))
            return p->pgid;
    }
    return -ESRCH;
}

/* Sends SIGPIPE to the caller, which writes to a pipe nobody reads. */
void signal_pipe(void) {
    signal_send(myproc(), SIGPIPE);
}

/* Ctrl-C and Ctrl-\ on the console. */
void signal_keyboard(word pgid, word quit) {
    if (pgid > 0)
        signal_group(pgid, quit ? (word)SIGQUIT : (word)SIGINT);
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
