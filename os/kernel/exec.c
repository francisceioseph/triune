/* exec.c: loading a TRIUNE executable (spec §12.6, ADR-0028).

   The file is a sequence of tryte pairs: a header of 8 words, then the
   text and data segments. exec builds a new address space with the text
   pages read-only, the data and bss pages writable, and a stack under
   STACK_TOP that holds the arguments. */
#include "kernel.h"

#define HEADER_OCTETS 48
#define CHUNK (2 * PAGE)          /* octets read at a time: a page of trytes */
#define EACCES 13
#define POINTERS 30               /* of argv and envp, written at a time */

static tryte octets[CHUNK + 2];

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

/* Copies n trytes of the file, starting at octet off, to user address va
   of the address space root. Returns 0, −ENOEXEC
   or −EIO.

   This loop runs for every tryte of every program the shell starts, so it
   works a run of trytes at a time, each run inside one page: one walk of
   the page table and one division for each run, and the pair of octets
   decoded inline, as pair() does. */
static word load(struct inode *ip, word root, word va, word off, word n) {
    while (n > 0) {
        word m = n;
        if (m > CHUNK / 2)
            m = CHUNK / 2;
        /* The buffer starts as far from a word boundary as the file's
           octet off is from the start of a block, which is a word
           boundary: readi then copies a word at a time, whatever the
           sizes of the program's sections. */
        tryte *buf = octets + ((off - (word)octets) % 3 + 3) % 3;
        word r = readi(ip, 0, (word)buf, off, 2 * m);
        if (r != 2 * m)
            return r < 0 ? r : -ENOEXEC;
        const tryte *src = buf;
        word left = m;
        word a = va;
        while (left > 0) {
            word in_page = a % PAGE;
            word pa = walkaddr(root, a - in_page);
            if (pa == 0)
                return -ENOEXEC;
            word k = PAGE - in_page;
            if (k > left)
                k = left;
            tryte *dst = (tryte *)(pa + in_page);
            tryte *end = dst + k;
            while (dst < end) {
                /* Two's complement in 16 bits: 0…9841 stand for
                   themselves, 55695…65535 for −9841…−1. */
                word v = (word)src[0] + 256 * (word)src[1];
                if (v > 9841) {
                    if (v < 55695)
                        return -ENOEXEC;
                    v = v - 65536;
                }
                *dst++ = (tryte)v;
                src = src + 2;
            }
            a = a + k;
            left = left - k;
        }
        va = va + m;
        off = off + 2 * m;
        n = n - m;
    }
    return 0;
}

/* Writes the strings of the arguments and the environment to the top of
   the stack, and below them the argv array and the envp array that follows
   it, of 8-octet pointers. strs holds the strings one after another, used
   octets in all: argc arguments, then envc variables. Returns the stack
   pointer, a multiple of 24, with argv there; or 0 if they do not fit. */
static word push_args(word root, const char *strs, word used, word argc, word envc) {
    word at = STACK_TOP - used;   /* where the next string is */
    if (copyout(root, at, (const tryte *)strs, used) < 0)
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
            if (copyout(root, sp + 8 * (i + 1) - k, some, k) < 0)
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
    word stack_base = STACK_TOP - STACK_PAGES * PAGE;
    word end = dbase + dsize + bss;
    if (hw[1] != 1 || tsize <= 0 || dsize < 0 || bss < 0
        || ip->size != HEADER_OCTETS + 2 * (tsize + dsize)
        || tbase % PAGE != 0 || dbase % PAGE != 0 || tbase < USER_BASE
        || dbase < tbase + tsize || end > stack_base
        || entry % 3 != 0 || entry < tbase || entry >= tbase + tsize) {
        iput(ip);
        return -ENOEXEC;
    }
    word root = uvmcreate();
    if (root == 0)
        err = -ENOMEM;
    if (err == 0 && (uvmgrow(root, tbase, tbase + tsize, PTE_TEXT) < 0
                     || uvmgrow(root, dbase, end, PTE_DATA) < 0
                     || uvmgrow(root, stack_base, STACK_TOP, PTE_DATA) < 0))
        err = -ENOMEM;
    if (err == 0)
        err = load(ip, root, tbase, HEADER_OCTETS, tsize);
    if (err == 0)
        err = load(ip, root, dbase, HEADER_OCTETS + 2 * tsize, dsize);
    iput(ip);
    word sp = 0;
    if (err == 0) {
        sp = push_args(root, strs, used, argc, envc);
        if (sp == 0)
            err = -E2BIG;
    }
    if (err != 0) {
        if (root != 0)
            uvmfree(root);
        return err;
    }

    word old = p->root;
    p->root = root;
    w_satp(satp_of(root));
    if (old != 0)
        uvmfree(old);
    p->brk = end;
    p->heap_base = end;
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
