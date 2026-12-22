/* trap.c: traps from U and from S, and device interrupts. */
#include "kernel.h"

#define PENDING ((volatile word *)(word)-8748)   /* interrupt controller (spec §9.8) */
#define ENABLE ((volatile word *)(word)-8745)
#define SIE_BITS 270                              /* S external (243) and S timer (27) */
#define SSTATUS_TO_USER -702                      /* SPP = U (−729), SPIE = 1 (27), SIE = 0 */
#define CAUSE_ECALL_U 9
#define CAUSE_TIMER -3
#define CAUSE_EXTERNAL -5
#define SIGILL 4
#define SIGTRAP 5
#define SIGBUS 7
#define SIGFPE 8
#define SIGSEGV 11

static word console_on, pointer_on;

/* Enables source (SOURCE_CONSOLE or SOURCE_POINTER) if on, else disables
   it, and leaves the other as it is. */
void source_enable(word source, word on) {
    if (source == SOURCE_CONSOLE)
        console_on = on;
    else if (source == SOURCE_POINTER)
        pointer_on = on;
    *ENABLE = console_on * SOURCE_CONSOLE + pointer_on * SOURCE_POINTER;
}

/* Whether trit n of v is 1. */
static word trit_set(word v, word n) {
    return (v >> n) - ((v >> (n + 1)) << 1) == 1;
}

void trapinit(void) {
    w_stvec((word)kernelvec);
    source_enable(SOURCE_CONSOLE, 1);
    source_enable(SOURCE_POINTER, 1);
    w_sie(SIE_BITS);
    sbi_set_timer(sbi_time() + QUANTUM);
}

/* Handles an interrupt. Returns 2 for the timer, 1 for a device, else 0. */
static word devintr(word cause) {
    if (cause == CAUSE_TIMER) {
        sbi_set_timer(sbi_time() + QUANTUM);
        clocktick();
        signal_tick();
        consoletick();
        pollwake();
        return 2;
    }
    if (cause == CAUSE_EXTERNAL) {
        word pending = *PENDING;
        if (trit_set(pending, 1))
            consoleintr();
        if (trit_set(pending, 3))
            pointerintr();
        pollwake();
        return 1;
    }
    return 0;
}

/* The signal of an exception (os/interface.md §2): a program that did what
   the machine cannot do, by its code (spec §7.4). */
static word fault_signal(word cause) {
    if (cause == 3)
        return SIGILL;
    if (cause == 4)
        return SIGTRAP;
    if (cause == 12)
        return SIGFPE;
    if (cause == 1 || cause == 5 || cause == 7 || cause == 13)
        return SIGBUS;            /* misaligned, or no octet */
    return SIGSEGV;
}

/* Says on the console why the process ends. */
static void report_fault(struct proc *p, word cause) {
    kputs("[kernel] pid ");
    kputnum(p->pid);
    kputs(" (");
    kputs(p->name);
    kputs("): ");
    if (cause == 14)
        kputs("instruction-page-fault");
    else if (cause == 15)
        kputs("load-page-fault");
    else if (cause == 16)
        kputs("store-page-fault");
    else {
        kputs("exception ");
        kputnum(cause);
    }
    kputs(" at address ");
    kputnum(r_stval());
    kputs("\n");
}

/* A trap from U: a system call, an interrupt, or a fault, which is a signal
   (ADR-0079). On the way back the process takes its signals. */
void usertrap(void) {
    struct proc *p = myproc();
    word cause = r_scause();
    if (cause == CAUSE_ECALL_U) {
        p->tf.epc = p->tf.epc + 3;
        syscall();
    } else if (cause < 0) {
        if (devintr(cause) == 2) {
            log_tick();
            yield();
        }
    } else {
        word fault = -EFAULT;
        if (cause >= 14 && cause <= 16)
            fault = space_fault(p->space, r_stval(),
                                cause == 14 ? ACCESS_FETCH : cause == 16 ? ACCESS_WRITE : ACCESS_READ);
        if (fault < 0) {
            word s = fault == -EIO ? SIGBUS : fault_signal(cause);
            if (!signal_fault(p, s)) {
                report_fault(p, cause);
                kexit(s);
            }
        }
    }
    signal_deliver(p);
    usertrapret();
}

/* Returns to the current process in U. */
_Noreturn void usertrapret(void) {
    struct proc *p = myproc();
    w_stvec((word)uservec);
    p->tf.kernel_sp = p->kstack_top;
    w_sscratch((word)&p->tf);
    w_sstatus(SSTATUS_TO_USER);
    w_sepc(p->tf.epc);
    userret(&p->tf);
    panic("userret returned");
}

/* A trap in S: an interrupt while the scheduler waits, or a kernel bug. */
void kerneltrap(void) {
    word cause = r_scause();
    if (cause >= 0) {
        kputs("kernel trap ");
        kputnum(cause);
        kputs(" at ");
        kputnum(r_sepc());
        kputs(", stval ");
        kputnum(r_stval());
        kputs("\n");
        panic("kernel trap");
    }
    devintr(cause);
}
