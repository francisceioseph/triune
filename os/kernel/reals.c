/* reals.c: the registers of real numbers of each thread (spec §13.7).

   They are off until a thread runs an instruction of extension "F", which is
   then illegal: the kernel turns them on, and the instruction runs again. The
   kernel itself uses none. So the registers of a thread stay in the machine
   when it traps, and go to its table entry only when another gets its turn and
   they changed; they come back only if a third one used them meanwhile. */
#include "kernel.h"

/* FS in trit t10 of sstatus. */
#define FS_UNCHANGED ((word)-59049)
#define FS_CHANGED 59049

/* Each hart knows whose registers it has, or NULL; they are worth something only
   if it is also where that thread ran last. FS is 1 only while the thread that
   runs is this one: whatever takes its turn or its registers away goes through
   reals_leave or reals_forget. */

/* Whether w is an instruction of extension "F", by its opcode (spec §13.5,
   §13.6). */
static word is_real(word w) {
    word opcode = w - ((w >> 6) << 6);
    return (word)((opcode >= 271 && opcode <= 279) || opcode == 300 || opcode == 303
                  || opcode == -294 || opcode == -291);
}

/* An illegal instruction w of t: returns 1 if it only wanted the registers,
   which t has from now on, all 0. */
word reals_begin(struct thread *t, word w) {
    if (t->reals || !is_real(w))
        return 0;
    t->reals = 1;
    memset_t((tryte *)t->real, 0, (word)sizeof(t->real));
    reals_forget(t);
    return 1;
}

/* t, which has the registers, runs no more, or its registers are about to be
   read: they go to t->real if they changed. */
void reals_leave(struct thread *t) {
    if (reals_state() == 1)
        reals_store(t->real);
}

/* t->real is about to change, or t is to have none: what the machine has of t
   is worth nothing, even if it changed. */
void reals_forget(struct thread *t) {
    for (word i = 0; i < hart_count(); i++) {
        if (hart_at(i)->reals == t)
            hart_at(i)->reals = NULL;
    }
    if (myhart()->reals == NULL)
        reals_drop();
}

/* t, which has the registers, goes back to its program: gives FS, as a part of
   sstatus. */
word reals_enter(struct thread *t) {
    struct hart *h = myhart();
    if (h->reals == t)
        return reals_state() == 1 ? FS_CHANGED : FS_UNCHANGED;
    reals_forget(t);              /* another hart may have old ones */
    reals_load(t->real);
    h->reals = t;
    return FS_UNCHANGED;
}
