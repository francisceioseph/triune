/* sysproc.c: the system calls about processes and memory. */
#include "kernel.h"

#define SIGCHLD 17

/* The strings of execve's arguments and environment, one after another. */
static char argbuf[ARG_MAX];
static char pathbuf[MAXPATH];

word sys_exit(void) {
    word code = arg(0) % 256;
    if (code < 0)
        code = code + 256;
    kexit(code * 256);
}

word sys_getpid(void) {
    return myproc()->pid;
}

word sys_getppid(void) {
    struct proc *p = myproc();
    return p->parent != NULL ? p->parent->pid : 0;
}

/* clone, with exactly the flags of fork: SIGCHLD and nothing else. */
word sys_clone(void) {
    if (arg(0) != SIGCHLD || arg(1) != 0)
        return -EINVAL;
    return kfork();
}

/* The pointer stored as 8 octets at user address addr (spec §11.2): user
   addresses are positive and below 2^40, so the low 6 octets hold it. */
static word fetchptr(word addr, word *out) {
    tryte o[8];
    if (copyin(myproc()->root, o, addr, 8) < 0)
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
        word len = copyinstr(myproc()->root, argbuf + *used, ptr, *room - 8);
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

word sys_kill(void) {
    return kkill(arg(0), arg(1));
}

word sys_yield(void) {
    yield();
    return 0;
}

/* brk(addr): moves the end of the heap to addr, and returns the end, which
   stays where it was if addr is 0 or cannot be reached. */
word sys_brk(void) {
    struct proc *p = myproc();
    word want = arg(0);
    word limit = STACK_TOP - STACK_PAGES * PAGE - PAGE;
    if (want == 0 || want < p->heap_base || want > limit)
        return p->brk;
    if (want > p->brk) {
        if (uvmgrow(p->root, p->brk, want, PTE_DATA) < 0) {
            uvmshrink(p->root, want, p->brk);
            return p->brk;
        }
    } else {
        uvmshrink(p->root, p->brk, want);
        w_satp(satp_of(p->root));   /* SFENCE.VMA: forget the pages unmapped (spec §8.10) */
    }
    p->brk = want;
    return want;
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
    if (copyout(myproc()->root, arg(0), u, 390) < 0)
        return -EFAULT;
    return 0;
}
