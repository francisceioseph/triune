/* trap.c: traps from U and from S, and device interrupts. */
#include "net.h"

#define PENDING ((volatile word *)(word)-8748)   /* interrupt controller (spec §9.8) */
#define ENABLE ((volatile word *)(word)-8745)
#define SIE_BITS 273                              /* S external (243), S timer (27), S software (3) */
#define SSTATUS_TO_USER -702                      /* SPP = U (−729), SPIE = 1 (27), SIE = 0, FS = 0 */
#define CAUSE_ILLEGAL 3
#define CAUSE_ECALL_U 9
#define CAUSE_CALL -1             /* another hart called */
#define CAUSE_TIMER -3
#define CAUSE_EXTERNAL -5
#define SIGILL 4
#define SIGTRAP 5
#define SIGBUS 7
#define SIGFPE 8
#define SIGSEGV 11

static word console_on, pointer_on, network_on;

/* Enables source if on, else disables it, and leaves the others as they are. That of
   the disk is always on. */
void source_enable(word source, word on) {
    if (source == SOURCE_CONSOLE)
        console_on = on;
    else if (source == SOURCE_POINTER)
        pointer_on = on;
    else if (source == SOURCE_NETWORK)
        network_on = on;
    *ENABLE = console_on * SOURCE_CONSOLE + SOURCE_DISK + pointer_on * SOURCE_POINTER
            + network_on * SOURCE_NETWORK;
}

/* Whether trit n of v is 1. */
static word trit_set(word v, word n) {
    return (v >> n) - ((v >> (n + 1)) << 1) == 1;
}

/* Each hart does this once. */
void trapinit(void) {
    w_stvec((word)kernelvec);
    if (myhart()->number == 0) {
        source_enable(SOURCE_CONSOLE, 1);
        source_enable(SOURCE_POINTER, 1);
    }
    w_sie(SIE_BITS);
    sbi_set_timer(sbi_time() + QUANTUM);
}

/* Handles an interrupt, also while a process waits for the disk in the middle
   of a call: a handler may only wake processes, and change what no call
   keeps across a copy to or from its program. Returns 2 if another process
   should have a turn, after the timer or the disk; else 1. */
static word devintr(word cause) {
    if (cause == CAUSE_TIMER) {
        sbi_set_timer(sbi_time() + QUANTUM);
        if (myhart()->number != 0)
            return 2;             /* the first hart keeps the time for all */
        clocktick();
        signal_tick();
        consoletick();
        tty_tick();
        net_tick();
        pollwake();
        return 2;
    }
    if (cause == CAUSE_CALL)
        clear_call();
    if (cause == CAUSE_EXTERNAL) {
        word pending = *PENDING;
        word keys = trit_set(pending, 1);
        word pointer = trit_set(pending, 3);
        if (keys)
            consoleintr();
        if (pointer)
            pointerintr();
        if (keys || pointer)
            pollwake();
        if (trit_set(pending, 5))
            net_intr();
        if (trit_set(pending, 2)) {
            diskintr();
            return 2;
        }
    }
    return 1;
}

/* The signal of an exception (os/interface.md §2): a program that did what
   the machine cannot do, by its code (spec §7.4). */
static word fault_signal(word cause) {
    if (cause == CAUSE_ILLEGAL)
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
static void report_fault(struct proc *p, word cause, word address) {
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
    kputnum(address);
    kputs("\n");
}

/* A trap from U: a system call, an interrupt, or a fault, which is a signal
   (ADR-0079). On the way back the process takes its signals. */
void usertrap(void) {
    kernel_lock();
    struct thread *t = mythread();
    struct proc *p = t->proc;
    word cause = r_scause();
    word address = r_stval();     /* before another process traps; or the instruction */
    if (cause == CAUSE_ECALL_U) {
        enter_kernel();
        t->tf.epc = t->tf.epc + 3;
        t->first = t->tf.a0;
        syscall();
        leave_kernel();
    } else if (cause < 0) {
        if (cause == CAUSE_TIMER && p->trace != NULL)
            trace_sample();
        if (devintr(cause) == 2) {
            if (disk_waiter == NULL)
                log_tick();
            yield();
        } else if (outranked()) {
            yield();
        }
    } else if (cause != CAUSE_ILLEGAL || !reals_begin(t, address)) {
        enter_kernel();
        word fault = -EFAULT;
        if (cause >= 14 && cause <= 16)
            fault = space_fault(p->space, address,
                                cause == 14 ? ACCESS_FETCH : cause == 16 ? ACCESS_WRITE : ACCESS_READ);
        if (fault < 0) {
            word s = fault == -EIO ? SIGBUS : fault_signal(cause);
            if (!signal_fault(t, s, address)) {
                report_fault(p, cause, address);
                kexit(s);
            }
        }
        leave_kernel();
    }
    to_program();
}

/* Goes on with the current thread in U, after its signals. */
_Noreturn void to_program(void) {
    struct thread *t = mythread();
    if (signal_waits(t)) {
        enter_kernel();
        signal_deliver(t);
    }
    w_stvec((word)uservec);
    t->tf.kernel_sp = t->kstack_top;
    t->tf.kernel_tp = (word)myhart();
    w_sscratch((word)&t->tf);
    w_sstatus(t->reals ? SSTATUS_TO_USER + reals_enter(t) : SSTATUS_TO_USER);
    w_sepc(t->tf.epc);
    kernel_unlock();
    userret(&t->tf);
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
    kernel_lock();
    devintr(cause);
    kernel_unlock();
}
