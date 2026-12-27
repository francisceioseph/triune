/* hart.c: the harts, the lock of the kernel, and the calls from one hart to
   another (ADR-0113).

   One hart at a time is in the kernel: it holds the lock from the trap on until
   it goes back to a program or waits for an interrupt. The lock belongs to the
   hart and not to the process, so that swtch passes it from one to the next. The
   harts get it in the order in which they asked, each with a ticket. With one
   hart there is nothing to lock, and nothing is. */
#include "kernel.h"

static struct hart harts[NHART];
static word count = 1;
static word tickets;              /* the next to give out, */
static word serving;              /* and the one that has the lock */

word hart_count(void) {
    return count;
}

struct hart *hart_at(word i) {
    return &harts[i];
}

/* The hart that starts the kernel. Those behind it get their stacks from start
   on; returns where these end. */
word hartinit(word start) {
    struct hart *h = &harts[0];
    w_tp(h);
    count = sbi_harts();
    start = (start + 23) / 24 * 24;
    for (word i = 0; i < count; i++) {
        harts[i].number = i;
        if (i > 0) {
            start = start + KSTACK;
            harts[i].stack = start;
        }
    }
    return start;
}

/* Starts the others, in hart_main. */
void hartstart(void) {
    for (word i = 1; i < count; i++)
        sbi_start_hart(i, (word)hart_entry, (word)&harts[i]);
}

/* Where another hart starts, on its stack and with tp set. */
_Noreturn void hart_main(void) {
    w_satp(kvm_satp());
    trapinit();
    kernel_lock();
    scheduler();
}

void kernel_lock(void) {
    if (count == 1)
        return;
    word mine = atomic_add(&tickets, 1);
    while (*(volatile word *)&serving != mine)
        ;
}

void kernel_unlock(void) {
    if (count > 1)
        serving++;
}

/* Calls a hart that waits, if there is one: there is more to run. */
word hart_wake_idle(void) {
    for (word i = 0; i < count; i++) {
        if (harts[i].idle) {
            harts[i].idle = 0;
            if (&harts[i] != myhart())
                sbi_call_hart(i);
            return 1;
        }
    }
    return 0;
}

/* A thread became runnable: a hart that waits looks for it. If none waits, the
   one whose thread has had the most time looks again, if that is clearly more
   than t had. */
void hart_wake(struct thread *t) {
    if (count == 1 || hart_wake_idle())
        return;
    struct hart *to = NULL;
    word most = claim_of(t) + CLAIM_QUANTUM / 3;
    for (word i = 0; i < count; i++) {
        struct hart *h = &harts[i];
        if (h != myhart() && h->thread != NULL && claim_of(h->thread) > most) {
            most = claim_of(h->thread);
            to = h;
        }
    }
    if (to != NULL)
        sbi_call_hart(to->number);
}

/* t runs, perhaps on another hart, and has something to look at: a signal. */
void hart_poke(struct thread *t) {
    if (t->hart != myhart())
        sbi_call_hart(t->hart->number);
}

/* Whether another hart runs in s, and may use its table right now. */
word hart_elsewhere(struct space *s) {
    if (count == 1)
        return 0;
    for (word i = 0; i < count; i++) {
        struct thread *t = harts[i].thread;
        if (t != NULL && &harts[i] != myhart() && t->proc->space == s)
            return 1;
    }
    return 0;
}

/* Some entry of a table that another hart may use has changed: no hart uses
   what it was any more. */
void sfence_all(void) {
    if (count > 1)
        sbi_fence();
    else
        sfence();
}
