/* exec.c: loading a TRIUNE executable (spec §12.6, ADR-0028).

   The file is a sequence of tryte pairs: a header of 8 words, then the
   text and data segments. exec reads the header and builds a new address
   space, with a region for each segment and a stack under STACK_TOP that
   holds the arguments and grows when it is touched. The segments are read when the program touches them
   (space.c). */
#include "kernel.h"

#define HEADER_OCTETS EXEC_HEADER
#define POINTERS 30               /* of argv and envp, written at a time */

/* The tryte held by two octets, little-endian two's complement; or 10000,
   which is not a tryte, if they hold none. */
static word pair(tryte lo, tryte hi) {
    word v = (word)lo + 256 * (word)hi;
    if (v >= 32768)
        v = v - 65536;
    if (v < -9841 || v > 9841)
        return 10000;
    return v;
}

/* Writes the strings of the arguments and the environment to the top of
   the stack, and below them the argv array and the envp array that follows
   it, of 8-octet pointers. strs holds the strings one after another, used
   octets in all: argc arguments, then envc variables. Returns the stack
   pointer, a multiple of 24, with argv there; or 0 if they do not fit. */
static word push_args(struct space *space, const char *strs, word used, word argc, word envc) {
    word at = STACK_TOP - used;   /* where the next string is */
    if (copyout(space, at, (const tryte *)strs, used) < 0)
        return 0;
    word n = argc + envc + 2;
    word sp = (at - n * 8) / 24 * 24;
    tryte some[8 * POINTERS];
    word k = 0;
    for (word i = 0; i < n; i++) {
        word v = 0;
        if (i != argc && i != n - 1) {
            v = at;
            word len = strlen_k(strs) + 1;
            at = at + len;
            strs = strs + len;
        }
        for (word j = 0; j < 8; j++) {
            some[k + j] = (tryte)(v % 256);
            v = v / 256;
        }
        k = k + 8;
        if (k == 8 * POINTERS || i == n - 1) {
            if (copyout(space, sp + 8 * (i + 1) - k, some, k) < 0)
                return 0;
            k = 0;
        }
    }
    return sp;
}

/* Replaces the current process's program with the executable at path,
   passing it the argc arguments and then the envc variables that strs
   holds, one string after another, used octets in all. Returns argc, which
   the system call leaves in a0 for the new program; or −errno, with the
   process unchanged. */
word kexec(const char *path, const char *strs, word used, word argc, word envc) {
    struct proc *p = myproc();
    word err = 0;
    struct inode *ip = namei(path, &err);
    if (ip == NULL)
        return err;
    if (ip->type != T_FILE) {
        iput(ip);
        return -EACCES;
    }
    tryte h[HEADER_OCTETS];
    word t[24];
    word got = readi(ip, 0, (word)h, 0, HEADER_OCTETS);
    if (got < 0) {
        iput(ip);
        return got;
    }
    word bad = (word)(got != HEADER_OCTETS);
    for (word i = 0; i < 24 && !bad; i++) {
        t[i] = pair(h[2 * i], h[2 * i + 1]);
        bad = (word)(t[i] == 10000);
    }
    if (bad || t[0] != 84 || t[1] != 88 || t[2] != 69) {
        iput(ip);
        return -ENOEXEC;
    }
    word hw[8];
    for (word j = 0; j < 8; j++)
        hw[j] = t[3 * j] + 19683 * (t[3 * j + 1] + 19683 * t[3 * j + 2]);
    word entry = hw[2], tbase = hw[3], tsize = hw[4];
    word dbase = hw[5], dsize = hw[6], bss = hw[7];
    word end = dbase + dsize + bss;
    if (hw[1] != 1 || tsize <= 0 || dsize < 0 || bss < 0
        || ip->size != HEADER_OCTETS + 2 * (tsize + dsize)
        || tbase % PAGE != 0 || dbase % PAGE != 0 || tbase < USER_BASE
        || dbase < tbase + tsize || end > BRK_TOP
        || entry % 3 != 0 || entry < tbase || entry >= tbase + tsize) {
        iput(ip);
        return -ENOEXEC;
    }
    if (file_writing(ip) || object_writing(ip)) {
        iput(ip);
        return -ETXTBSY;
    }
    word sp = 0;
    err = -ENOMEM;
    struct space *space = space_new();
    struct object *object = space != NULL ? object_program(ip, tsize, dsize) : NULL;
    if (object != NULL) {
        word pages = (tsize + PAGE - 1) / PAGE;
        struct region text = region_of_zeros(tbase, tbase + pages * PAGE);
        text.flags = PTE_TEXT;
        text.object = object;
        struct region data = region_of_zeros(dbase, dbase + (dsize + PAGE - 1) / PAGE * PAGE);
        data.object = object;
        data.first = pages;
        struct region rest = region_of_zeros(data.end, (end + PAGE - 1) / PAGE * PAGE);
        struct region stack = region_of_zeros(STACK_TOP - PAGE, STACK_TOP);
        space->heap_base = end;
        space->brk = end;
        if (space_add(space, &text) == 0 && space_add(space, &data) == 0
            && (rest.end <= rest.start || space_add(space, &rest) == 0)
            && space_add(space, &stack) == 0) {
            sp = push_args(space, strs, used, argc, envc);
            err = sp == 0 ? -E2BIG : 0;
        }
        object_put(object);       /* its regions hold it */
    }
    iput(ip);
    if (err != 0) {
        if (space != NULL)
            space_put(space);
        return err;
    }

    struct space *old = p->space;
    p->space = space;
    w_satp(satp_of(space->root));
    if (old != NULL)
        space_put(old);
    give_back(p);
    memset_t((tryte *)&p->tf, 0, (word)sizeof(struct trapframe));
    p->tf.epc = entry;
    p->tf.sp = sp;
    p->tf.a0 = argc;
    p->tf.a1 = sp;
    p->tf.a2 = sp + 8 * (argc + 1);
    signal_exec(p);
    const char *last = path;
    for (const char *s = path; *s; s++) {
        if (*s == '/')
            last = s + 1;
    }
    strncpy_k(p->name, last, 15);
    p->name[15] = 0;
    return argc;
}
