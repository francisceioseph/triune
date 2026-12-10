/* sysproc.c: the system calls about processes and memory. */
#include "kernel.h"

#define SIGCHLD 17
#define ARGLEN 256

static char argbuf[MAXARG][ARGLEN];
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

/* execve(path, argv, envp): the environment is ignored. */
word sys_execve(void) {
    if (fetchstr(arg(0), pathbuf, MAXPATH) < 0)
        return -EFAULT;
    char *argv[MAXARG + 1];
    word argc = 0;
    word uargv = arg(1);
    for (;;) {
        word ptr;
        if (fetchptr(uargv + 8 * argc, &ptr) < 0)
            return -EFAULT;
        if (ptr == 0)
            break;
        if (argc == MAXARG)
            return -E2BIG;
        if (fetchstr(ptr, argbuf[argc], ARGLEN) < 0)
            return -E2BIG;
        argv[argc] = argbuf[argc];
        argc++;
    }
    argv[argc] = NULL;
    return kexec(pathbuf, argv, argc);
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
