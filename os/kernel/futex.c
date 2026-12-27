/* futex.c: threads that wait on a word of memory (ADR-0114).

   A lock, or whatever else a program builds, is a word that its threads change
   with LR.W and SC.W. Only one that must wait calls the kernel, and only one that
   knows of such a one wakes it. The word is a machine word, since that is what an
   instruction can change as a whole. */
#include "kernel.h"

#define FUTEX_WAIT 0
#define FUTEX_WAKE 1
#define FUTEX_WAIT_UNTIL 9        /* FUTEX_WAIT_BITSET of Linux, without the set */
#define FUTEX_PRIVATE 128         /* only this process uses it: nothing to gain here */
#define FUTEX_REALTIME 256        /* the time to wait until is since 1970 */

static word futexes;              /* what all who wait sleep for */
static word turns;

/* Waits while the word at addr is value, until a wake or deadline, 0 for none. */
static word futex_wait(word addr, word value, word deadline) {
    struct thread *t = mythread();
    word now;
    if (copyin(t->proc->space, (tryte *)&now, addr, 3) < 0)
        return -EFAULT;
    /* From here on nobody else comes into the kernel before this one sleeps. */
    if (now != value)
        return -EAGAIN;
    if (space_place(t->proc->space, addr, &t->futex, &t->at) < 0)
        return -EFAULT;
    t->turn = turns;
    turns++;
    word r = 0;
    while (t->futex != NULL && r == 0) {
        if (interrupted())
            r = -ERESTART;
        else if (deadline != 0 && sbi_time() >= deadline)
            r = -ETIMEDOUT;
        else
            sleep_until(&futexes, deadline);
    }
    t->futex = NULL;
    return r;
}

/* Wakes n of those who wait on the word at addr, the first ones first. Returns how
   many, or −EFAULT. */
static word wake(word addr, word n) {
    void *base;
    word at;
    if (space_place(myproc()->space, addr, &base, &at) < 0)
        return -EFAULT;
    word woken = 0;
    while (woken < n) {
        struct thread *first = NULL;
        for (word i = 0; i < thread_top; i++) {
            struct thread *t = thread_at(i);
            if (t->state != UNUSED && t->futex == base && t->at == at
                && (first == NULL || t->turn < first->turn))
                first = t;
        }
        if (first == NULL)
            break;
        first->futex = NULL;
        if (first->state == SLEEPING)
            make_ready(first);
        woken++;
    }
    return woken;
}

void futex_wake(word addr, word n) {
    wake(addr, n);
}

/* futex(addr, operation, value, timeout): FUTEX_WAIT waits as long as the word at
   addr is value, for at most the timespec at timeout, if it is not 0;
   FUTEX_WAIT_UNTIL until that time of the monotonic clock, or of the other one;
   FUTEX_WAKE wakes value of those who wait. */
word sys_futex(void) {
    word op = arg(1);
    word realtime = (word)(op >= FUTEX_REALTIME);
    if (realtime)
        op = op - FUTEX_REALTIME;
    if (op >= FUTEX_PRIVATE)
        op = op - FUTEX_PRIVATE;
    if (arg(0) % 3 != 0)
        return -EINVAL;
    if (op == FUTEX_WAKE)
        return arg(2) < 0 ? -EINVAL : wake(arg(0), arg(2));
    if (op != FUTEX_WAIT && op != FUTEX_WAIT_UNTIL)
        return -ENOSYS;
    word deadline = 0;
    if (arg(3) != 0) {
        word ticks;
        word r = timespec_ticks(arg(3), &ticks, op == FUTEX_WAIT_UNTIL && realtime);
        if (r < 0)
            return r;
        deadline = op == FUTEX_WAIT ? start_again(sbi_time() + ticks) : ticks;
        if (deadline <= 0)
            deadline = 1;         /* long ago */
    }
    return futex_wait(arg(0), arg(2), deadline);
}
