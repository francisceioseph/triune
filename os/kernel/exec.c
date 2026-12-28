/* exec.c: loading a TRIUNE executable (spec §12.6, ADR-0028).

   The file is a sequence of tryte pairs: a header of 28 words, then the
   text, the constants and the data. exec reads the header and builds a new
   address space, with a region for each segment and a stack under STACK_TOP
   that holds the arguments and grows when it is touched. The shared libraries
   that the header names are mapped the same way, each at the addresses in its
   own header (ADR-0083). The segments are read when the program touches them
   (space.c). */
#include "kernel.h"

/* The words of the header. */
#define HEADER_WORDS 28
#define H_VERSION 1
#define H_STAMP 2
#define H_ENTRY 3
#define H_SEGMENT 4               /* the address and the size of each */
#define H_BSS 10
#define H_USES 11
#define H_LIBRARY 12              /* three words of name, and a stamp, for each */
#define MAX_USES 4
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

/* Reads the header of the executable ip into h. Returns 0, or −errno: also
   if it breaks a rule of spec §12.6 that a program and a library share, or
   its segments lie outside low … high. */
static word read_header(struct inode *ip, word h[HEADER_WORDS], word low, word high) {
    if (ip->type != T_FILE)
        return -EACCES;
    tryte octets[EXEC_HEADER];
    word got = readi(ip, 0, (word)octets, 0, EXEC_HEADER);
    if (got < 0)
        return got;
    if (got != EXEC_HEADER)
        return -ENOEXEC;
    for (word i = 0; i < HEADER_WORDS; i++) {
        word t[3];
        for (word j = 0; j < 3; j++) {
            t[j] = pair(octets[6 * i + 2 * j], octets[6 * i + 2 * j + 1]);
            if (t[j] == 10000)
                return -ENOEXEC;
        }
        if (i == 0 && (t[0] != 84 || t[1] != 88 || t[2] != 69))
            return -ENOEXEC;
        h[i] = t[0] + 19683 * (t[1] + 19683 * t[2]);
    }
    word trytes = 0;
    word at = low;
    for (word i = 0; i < SEGMENTS; i++) {
        word base = h[H_SEGMENT + 2 * i], size = h[H_SEGMENT + 2 * i + 1];
        if (base % PAGE != 0 || base < at || base > high || size < 0 || size > high - base)
            return -ENOEXEC;
        at = base + size;
        trytes = trytes + size;
    }
    if (h[H_VERSION] != 2 || h[H_SEGMENT + 1] == 0 || h[H_BSS] < 0 || h[H_BSS] > high - at
        || h[H_USES] < 0 || h[H_USES] > MAX_USES || ip->size != EXEC_HEADER + 2 * trytes)
        return -ENOEXEC;
    return 0;
}

/* Maps the segments of the executable ip, whose header is h. Returns 0, or
   −errno. */
static word map_segments(struct space *space, struct inode *ip, const word h[HEADER_WORDS]) {
    if (file_writing(ip) || object_writing(ip))
        return -ETXTBSY;
    word size[SEGMENTS];
    for (word i = 0; i < SEGMENTS; i++)
        size[i] = h[H_SEGMENT + 2 * i + 1];
    struct object *object = object_program(ip, size);
    if (object == NULL)
        return -ENOMEM;
    word err = 0;
    word first = 0;
    word end = 0;                 /* of the data, and of its last page */
    for (word i = 0; i < SEGMENTS && err == 0; i++) {
        word base = h[H_SEGMENT + 2 * i];
        word pages = (size[i] + PAGE - 1) / PAGE;
        struct region r = region_of_zeros(base, base + pages * PAGE);
        r.flags = i == 0 ? PTE_TEXT : i == 1 ? PTE_READ : PTE_DATA;
        r.object = object;
        r.first = first;
        first = first + pages;
        end = base + size[i];
        /* A program may name a library twice, or two at the same addresses. */
        err = space_free(space, r.start, r.end) ? space_add(space, &r) : -ENOEXEC;
    }
    end = end + h[H_BSS];
    struct region rest = region_of_zeros((end - h[H_BSS] + PAGE - 1) / PAGE * PAGE,
                                         (end + PAGE - 1) / PAGE * PAGE);
    if (err == 0 && rest.end > rest.start)
        err = space_free(space, rest.start, rest.end) ? space_add(space, &rest) : -ENOEXEC;
    object_put(object);           /* its regions hold it */
    return err;
}

static void explain(const char *path, const char *why, const char *file, const char *end) {
    kputs("[kernel] ");
    kputs(path);
    kputs(why);
    kputs(file);
    kputs(end);
}

/* Maps the library that the four words at u name, for the program at path.
   Returns 0, or −errno: −ENOEXEC, which the console explains, if the library
   is not there or is not the one the program was linked with. */
static word map_library(struct space *space, const word *u, const char *path) {
    char file[15] = "/lib/";
    for (word i = 0; i < 9; i++) {
        /* The digits of a word in base 19 683, all of them characters. */
        word v = u[i / 3];
        for (word j = 0; j < i % 3; j++)
            v = v / 19683;
        v = v % 19683;
        if (v < 0 || v > 126 || v == '/')
            return -ENOEXEC;
        file[5 + i] = (char)v;
    }
    file[14] = 0;
    word err = 0;
    struct inode *ip = namei(NULL, file, 1, &err);
    if (ip == NULL) {
        explain(path, " needs ", file, ", which is not there\n");
        return err == -EIO ? err : -ENOEXEC;
    }
    word h[HEADER_WORDS];
    err = read_header(ip, h, BRK_TOP, MMAP_LOW);
    if (err == -ENOEXEC || err == -EACCES || (err == 0 && (h[H_STAMP] == 0 || h[H_STAMP] != u[3]))) {
        explain(path, " was made for another ", file, "\n");
        err = -ENOEXEC;
    }
    if (err == 0)
        err = map_segments(space, ip, h);
    iput(ip);
    return err;
}

/* Replaces the current process's program with the executable at path,
   passing it the argc arguments and then the envc variables that strs
   holds, one string after another, used octets in all. Returns argc, which
   the system call leaves in a0 for the new program; or −errno, with the
   process unchanged. */
word kexec(const char *path, const char *strs, word used, word argc, word envc) {
    struct proc *p = myproc();
    word err = 0;
    struct inode *ip = namei(NULL, path, 1, &err);
    if (ip == NULL)
        return err;
    word h[HEADER_WORDS];
    word euid = (int)ip->mode & S_ISUID ? ip->uid : p->euid;
    word egid = (int)ip->mode & S_ISGID ? ip->gid : p->egid;
    err = ip->type == T_FILE ? allowed(ip, MAY_EXEC) : -EACCES;
    if (err == 0)
        err = read_header(ip, h, USER_BASE, BRK_TOP);
    word entry = 0;
    if (err == 0) {
        word text = h[H_SEGMENT];
        entry = h[H_ENTRY];
        if (h[H_STAMP] != 0 || entry % 3 != 0 || entry < text || entry >= text + h[H_SEGMENT + 1])
            err = -ENOEXEC;
    }
    if (err != 0) {
        iput(ip);
        return err;
    }
    struct space *space = space_new();
    err = space != NULL ? map_segments(space, ip, h) : -ENOMEM;
    if (err == 0)
        iread(ip);
    iput(ip);
    for (word i = 0; i < h[H_USES] && err == 0; i++)
        err = map_library(space, &h[H_LIBRARY + 4 * i], path);
    word sp = 0;
    if (err == 0) {
        space->heap_base = h[H_SEGMENT + 4] + h[H_SEGMENT + 5] + h[H_BSS];
        space->brk = space->heap_base;
        struct region stack = region_of_zeros(STACK_TOP - PAGE, STACK_TOP);
        err = space_add(space, &stack);
        if (err == 0) {
            sp = push_args(space, strs, used, argc, envc);
            err = sp == 0 ? -E2BIG : 0;
        }
    }
    if (err != 0) {
        if (space != NULL)
            space_put(space);
        return err;
    }

    /* path is in a buffer that others use while this process waits. */
    const char *last = path;
    for (const char *s = path; *s; s++) {
        if (*s == '/')
            last = s + 1;
    }
    char name[16];
    strncpy_k(name, last, 15);
    name[15] = 0;
    alone();
    struct thread *t = mythread();
    t->tid = p->pid;
    t->clear = 0;
    struct space *old = p->space;
    p->space = space;
    w_satp(satp_of(space->root));
    if (old != NULL)
        space_put(old);
    give_back(p);
    memset_t((tryte *)&t->tf, 0, (word)sizeof(struct trapframe));
    reals_forget(t);
    t->reals = 0;
    p->euid = euid;
    p->suid = euid;
    p->egid = egid;
    p->sgid = egid;
    t->tf.epc = entry;
    t->tf.sp = sp;
    t->tf.a0 = argc;
    t->tf.a1 = sp;
    t->tf.a2 = sp + 8 * (argc + 1);
    signal_exec(p);
    close_on_exec(p);
    strncpy_k(p->name, name, 16);
    if (p->trace != NULL)
        trace_exec();
    return argc;
}
