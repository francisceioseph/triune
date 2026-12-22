/* reals.c: the registers of real numbers of each process (spec §13.7).

   They are off until a process runs an instruction of extension "F", which is
   then illegal: the kernel turns them on, and the instruction runs again. The
   kernel itself uses none. So the registers of a process stay in the machine
   when it traps, and go to its table entry only when another gets its turn and
   they changed; they come back only if a third one used them meanwhile. */
#include "kernel.h"

/* FS in trit t10 of sstatus. */
#define FS_UNCHANGED ((word)-59049)
#define FS_CHANGED 59049

/* Whose registers the machine has, or NULL. FS is 1 only while the process that
   runs is this one: whatever takes its turn or its registers away goes through
   reals_leave or reals_forget. */
static struct proc *owner;

/* Whether w is an instruction of extension "F", by its opcode (spec §13.5,
   §13.6). */
static word is_real(word w) {
    word opcode = w - ((w >> 6) << 6);
    return (word)((opcode >= 271 && opcode <= 279) || opcode == 300 || opcode == 303
                  || opcode == -294 || opcode == -291);
}

/* An illegal instruction w of p: returns 1 if it only wanted the registers,
   which p has from now on, all 0. */
word reals_begin(struct proc *p, word w) {
    if (p->reals || !is_real(w))
        return 0;
    p->reals = 1;
    memset_t((tryte *)p->real, 0, (word)sizeof(p->real));
    reals_forget(p);
    return 1;
}

/* p, which has the registers, runs no more, or its registers are about to be
   read: they go to p->real if they changed. */
void reals_leave(struct proc *p) {
    if (reals_state() == 1)
        reals_store(p->real);
}

/* p->real is about to change, or p is to have none: what the machine has of p
   is worth nothing, even if it changed. */
void reals_forget(struct proc *p) {
    if (owner == p) {
        owner = NULL;
        reals_drop();
    }
}

/* p, which has the registers, goes back to its program: gives FS, as a part of
   sstatus. */
word reals_enter(struct proc *p) {
    if (owner == p)
        return reals_state() == 1 ? FS_CHANGED : FS_UNCHANGED;
    reals_load(p->real);
    owner = p;
    return FS_UNCHANGED;
}
