/* sysproc.c: the system calls about processes and memory. */
#include "kernel.h"

#define SIGCHLD 17

/* The strings of execve's arguments and environment, one after another. */
static char argbuf[ARG_MAX];
static char pathbuf[MAXPATH];

/* Writes v at o, as k octets of a structure, least significant first. */
static void octets_of(tryte *o, word v, word k) {
    for (word i = 0; i < k; i++) {
        o[i] = (tryte)(v % 256);
        v = v / 256;
    }
}

/* The wait status for the exit code in argument 0. */
static word exit_status(void) {
    word code = arg(0) % 256;
    return (code < 0 ? code + 256 : code) * 256;
}

/* exit ends the thread, and exit_group the process. */
word sys_exit(void) {
    thread_end(exit_status());
}

word sys_exit_group(void) {
    kexit(exit_status());
}

word sys_gettid(void) {
    return mythread()->tid;
}

/* set_tid_address(addr): the word there becomes 0 when the thread ends. Returns
   its number. */
word sys_set_tid_address(void) {
    mythread()->clear = arg(0);
    return mythread()->tid;
}

/* tgkill(pid, tid, signal): to one thread of a process. */
word sys_tgkill(void) {
    return signal_thread(arg(0), arg(1), arg(2));
}

word sys_getpid(void) {
    return myproc()->pid;
}

word sys_getppid(void) {
    struct proc *p = myproc();
    return p->parent != NULL ? p->parent->pid : 0;
}

#define CLONE_VM 256
#define CLONE_VFORK 16384
#define CLONE_THREAD_FLAGS 4001536 /* 0x3D0F00: VM, FS, FILES, SIGHAND, THREAD, SYSVSEM,
                                      SETTLS, PARENT_SETTID and CHILD_CLEARTID */

/* clone(flags, stack), with the flags of fork, SIGCHLD and nothing else; or
   with those of posix_spawn, whose child borrows the memory and may start on
   another stack; or with those of pthread_create, for a thread:
   clone(flags, stack, number, tls, clear), where the word at number gets the
   number of the thread. */
word sys_clone(void) {
    if (arg(0) == CLONE_THREAD_FLAGS) {
        if (arg(1) <= 0 || arg(2) % 3 != 0 || arg(4) % 3 != 0)
            return -EINVAL;
        /* First to see that it can be written: the thread may run at once. */
        word tid = 0;
        if (copyout(myproc()->space, arg(2), (tryte *)&tid, 3) < 0)
            return -EFAULT;
        tid = thread_new(arg(1), arg(3), arg(4));
        if (tid > 0)
            copyout(myproc()->space, arg(2), (tryte *)&tid, 3);
        return tid;
    }
    word borrow = (word)(arg(0) == CLONE_VM + CLONE_VFORK + SIGCHLD);
    if ((!borrow && (arg(0) != SIGCHLD || arg(1) != 0)) || arg(1) < 0)
        return -EINVAL;
    return kfork(borrow, arg(1));
}

/* The pointer stored as 8 octets at user address addr (spec §11.2): user
   addresses are positive and below 2^40, so the low 6 octets hold it. */
static word fetchptr(word addr, word *out) {
    tryte o[8];
    if (copyin(myproc()->space, o, addr, 8) < 0)
        return -EFAULT;
    word v = 0;
    for (word k = 5; k >= 0; k--)
        v = v * 256 + (word)o[k];
    *out = v;
    return 0;
}

/* Copies the strings of the vector at user address uvec into argbuf, from
   *used on. *room is what is left of ARG_MAX, of which each string takes
   its octets, its 0 and a pointer. Returns how many there are, or −errno. */
static word fetchvec(word uvec, word *used, word *room) {
    word n = 0;
    for (;;) {
        word ptr;
        if (fetchptr(uvec + 8 * n, &ptr) < 0)
            return -EFAULT;
        if (ptr == 0)
            return n;
        if (*room <= 8)
            return -E2BIG;
        word len = copyinstr(myproc()->space, argbuf + *used, ptr, *room - 8);
        if (len == -2)
            return -E2BIG;
        if (len < 0)
            return -EFAULT;
        *used = *used + len + 1;
        *room = *room - len - 9;
        n++;
    }
}

/* execve(path, argv, envp): envp may be NULL, an empty environment. */
word sys_execve(void) {
    word r = fetchstr(arg(0), pathbuf, MAXPATH);
    if (r < 0)
        return r;
    word used = 0;
    word room = ARG_MAX;
    word argc = fetchvec(arg(1), &used, &room);
    if (argc < 0)
        return argc;
    word envc = 0;
    if (arg(2) != 0)
        envc = fetchvec(arg(2), &used, &room);
    if (envc < 0)
        return envc;
    return kexec(pathbuf, argbuf, used, argc, envc);
}

/* wait4(pid, status, options, rusage): rusage must be NULL. */
word sys_wait4(void) {
    if (arg(3) != 0)
        return -EINVAL;
    return kwait(arg(0), arg(1), arg(2));
}

word sys_waitid(void) {
    return kwaitid(arg(0), arg(1), arg(2), arg(3));
}

word sys_kill(void) {
    return kkill(arg(0), arg(1));
}

word sys_yield(void) {
    yield();
    return 0;
}

#define PRIO_PROCESS 0
#define PRIO_PGRP 1
#define PRIO_USER 2

/* Whether p is one that which and who mean, as getpriority and setpriority take
   them: 0 is the current process, its group or its user. */
static word is_meant(struct proc *p, word which, word who) {
    struct proc *me = myproc();
    if (p->state == UNUSED || p->state == USED || p->state == ZOMBIE)
        return 0;
    if (which == PRIO_PROCESS)
        return (word)(p->pid == (who == 0 ? me->pid : who));
    if (which == PRIO_PGRP)
        return (word)(p->pgid == (who == 0 ? me->pgid : who));
    return (word)(p->uid == (who == 0 ? me->uid : who));
}

/* getpriority(which, who): 20 less the lowest nice value among them, which is
   never negative, as Linux gives it. */
word sys_getpriority(void) {
    if (arg(0) < PRIO_PROCESS || arg(0) > PRIO_USER)
        return -EINVAL;
    word best = -ESRCH;
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (is_meant(p, arg(0), arg(1)) && 20 - p->nice > best)
            best = 20 - p->nice;
    }
    return best;
}

/* setpriority(which, who, nice): only root makes a process less nice. */
word sys_setpriority(void) {
    if (arg(0) < PRIO_PROCESS || arg(0) > PRIO_USER)
        return -EINVAL;
    word nice = arg(2) < -20 ? -20 : arg(2) > 19 ? 19 : arg(2);
    struct proc *me = myproc();
    word err = -ESRCH;
    for (word i = 0; i < NPROC; i++) {
        struct proc *p = proc_at(i);
        if (!is_meant(p, arg(0), arg(1)))
            continue;
        if (me->euid != 0 && me->euid != p->uid && me->euid != p->euid)
            err = -EPERM;
        else if (me->euid != 0 && nice < p->nice)
            err = -EACCES;
        else {
            p->nice = nice;
            if (err == -ESRCH)
                err = 0;
        }
    }
    return err;
}

/* sched_getaffinity(pid, size, mask): a process may run on every hart. */
word sys_getaffinity(void) {
    tryte mask[8];
    if (arg(1) < 8)
        return -EINVAL;
    memset_t(mask, 0, 8);
    word all = 1;
    for (word i = 0; i < hart_count(); i++)
        all = all * 2;
    octets_of(mask, all - 1, 8);
    if (copyout(myproc()->space, arg(2), mask, 8) < 0)
        return -EFAULT;
    return 8;
}

/* uname: struct utsname, six fields of 65 octets. */
word sys_uname(void) {
    tryte u[390];
    memset_t(u, 0, 390);
    const char *fields[5];
    fields[0] = "Triune";
    fields[1] = "triune";
    fields[2] = "0.4";
    fields[3] = "M4";
    fields[4] = "triune";
    for (word f = 0; f < 5; f++) {
        const char *s = fields[f];
        for (word i = 0; s[i]; i++)
            u[65 * f + i] = (tryte)(int)s[i];
    }
    if (copyout(myproc()->space, arg(0), u, 390) < 0)
        return -EFAULT;
    return 0;
}

/* sysinfo: struct sysinfo, whose memory is counted in pages. */
word sys_sysinfo(void) {
    tryte s[112];
    memset_t(s, 0, 112);
    octets_of(s, sbi_time() / clock_frequency(), 8);
    octets_of(s + 32, ktotal(), 8);
    octets_of(s + 40, kfree_pages(), 8);
    octets_of(s + 56, object_idle() + stacks_idle(), 8);
    octets_of(s + 80, proc_count(), 2);
    octets_of(s + 104, PAGE, 4);
    if (copyout(myproc()->space, arg(0), s, 112) < 0)
        return -EFAULT;
    return 0;
}

/* getrusage: the time and the page faults of the process, or of its children.
   The time is not divided between the program and the kernel (ADR-0092): all
   of it is in ru_utime. */
word sys_getrusage(void) {
    struct proc *p = myproc();
    if (arg(0) != 0 && arg(0) != -1)
        return -EINVAL;
    tryte r[144];
    memset_t(r, 0, 144);
    word ticks = arg(0) == 0 ? proc_ticks(p) : p->ccpu;
    word f = clock_frequency();
    octets_of(r, ticks / f, 8);
    octets_of(r + 8, ticks % f * 1000000 / f, 8);
    struct usage *u = arg(0) == 0 ? &p->used : &p->cused;
    octets_of(r + 64, u->minflt, 8);
    octets_of(r + 72, u->majflt, 8);
    octets_of(r + 88, u->reads, 8);
    octets_of(r + 96, u->writes, 8);
    octets_of(r + 128, u->waits, 8);
    octets_of(r + 136, u->turns, 8);
    if (copyout(p->space, arg(1), r, 144) < 0)
        return -EFAULT;
    return 0;
}
