/* object.c: pages that several processes may use (ADR-0080, ADR-0082).

   A program: a file holds each tryte of it in two octets (spec §12.6). A page
   is decoded when a program first touches it. The pages stay after the last
   process ends, until memory is wanted or the file is opened to be written.

   A file that is mapped: a page holds the octets of one block, so nothing is
   converted. While it is here, the page is what the file holds: readi and
   writei use it. It goes back to the disk with msync, and when it is
   unmapped.

   Memory: pages of zeros that processes share. */
#include "kernel.h"

#define PER_TABLE 729
#define NTABLES 9

struct object {
    word kind;                    /* 0 if free, or as below */
    struct inode *ip;             /* the file, held while a space holds the object */
    word inum;
    word holds;                   /* the regions that use it, and the call that runs */
    word used;                    /* a program: when it was last let go of */
    word size[SEGMENTS];          /* a program: the trytes of its segments */
    word pages;
    word writable;                /* a file: some mapping may write to it */
    word dirty;                   /* a file: some mapping did */
    word promised;                /* pages promised for it, its tables included */
    word tables;
    word table[NTABLES];          /* pages of words: where each page is, or 0 */
};
#define PROGRAM 1
#define MAPPED 2
#define MEMORY 3

static struct object objects[NOBJECT];
static word now;                  /* counts the programs let go of */
static tryte octets[2 * PAGE + 2];

/* Where the address of page k is kept; k is less than o->pages. */
static word *place(struct object *o, word k) {
    return (word *)o->table[k / PER_TABLE] + k % PER_TABLE;
}

static struct object *program_of(word inum) {
    for (word i = 0; i < NOBJECT; i++) {
        if (objects[i].kind == PROGRAM && objects[i].inum == inum)
            return &objects[i];
    }
    return NULL;
}

/* Frees the pages of an object from page first on. */
static void free_pages(struct object *o, word first) {
    for (word k = first; k < o->pages; k++) {
        word *e = place(o, k);
        if (*e != 0)
            kfree(*e);
        *e = 0;
    }
}

/* Frees an object that nothing holds. */
static void drop(struct object *o) {
    free_pages(o, 0);
    for (word i = 0; i < o->tables; i++)
        kfree(o->table[i]);
    o->kind = 0;
}

/* Frees the program let go of the longest ago. Returns 0 if there is none. */
word object_reclaim(void) {
    struct object *old = NULL;
    for (word i = 0; i < NOBJECT; i++) {
        struct object *o = &objects[i];
        if (o->kind != 0 && o->holds == 0 && (old == NULL || o->used < old->used))
            old = o;
    }
    if (old == NULL)
        return 0;
    drop(old);
    return 1;
}

/* The pages that object_reclaim could free. */
word object_idle(void) {
    word n = 0;
    for (word i = 0; i < NOBJECT; i++) {
        struct object *o = &objects[i];
        if (o->kind == 0 || o->holds > 0)
            continue;
        n = n + o->tables;
        for (word k = 0; k < o->pages; k++) {
            if (*place(o, k) != 0)
                n++;
        }
    }
    return n;
}

/* Whether a process runs the file. */
word object_busy(word inum) {
    struct object *o = program_of(inum);
    return (word)(o != NULL && o->holds > 0);
}

/* The file is about to change: forgets the program, which no process runs. */
void object_forget(word inum) {
    struct object *o = program_of(inum);
    if (o != NULL && o->holds == 0)
        drop(o);
}

/* Promises that the object may have n pages, its tables included. Returns 0,
   or −ENOMEM. */
static word promise(struct object *o, word n) {
    if (n <= o->promised)
        return 0;
    if (kcommit(n - o->promised) < 0)
        return -ENOMEM;
    o->promised = n;
    return 0;
}

/* A new object of up to pages pages, held once, which promises its tables; or
   NULL without memory. */
static struct object *object_new(word kind, word pages) {
    struct object *o = NULL;
    do {
        for (word i = 0; i < NOBJECT && o == NULL; i++) {
            if (objects[i].kind == 0)
                o = &objects[i];
        }
    } while (o == NULL && object_reclaim());
    word tables = (pages + PER_TABLE - 1) / PER_TABLE;
    if (o == NULL || tables > NTABLES)
        return NULL;
    memset_t((tryte *)o, 0, (word)sizeof(struct object));
    if (promise(o, tables) < 0)
        return NULL;
    o->kind = kind;
    o->holds = 1;
    o->pages = pages;
    while (o->tables < tables) {
        o->table[o->tables] = kalloc();
        o->tables++;
    }
    return o;
}

/* One more region uses the object, which something holds. */
void object_hold(struct object *o) {
    o->holds++;
}

void object_put(struct object *o) {
    o->holds--;
    if (o->holds > 0)
        return;
    struct inode *ip = o->ip;
    kuncommit(o->promised);
    o->promised = 0;
    o->ip = NULL;
    if (o->kind == PROGRAM) {
        o->used = now;
        now++;
    } else {
        if (ip != NULL)
            ip->mapped = NULL;
        drop(o);
    }
    if (ip != NULL)
        iput(ip);                 /* forgets the program if the file is gone */
}

/* The object of the executable ip, whose segments have these sizes, held for
   the caller. Returns NULL without memory. */
struct object *object_program(struct inode *ip, const word size[SEGMENTS]) {
    struct object *o = program_of(ip->inum);
    if (o != NULL) {
        o->holds++;
    } else {
        word pages = 0;
        for (word i = 0; i < SEGMENTS; i++)
            pages = pages + (size[i] + PAGE - 1) / PAGE;
        o = object_new(PROGRAM, pages);
        if (o == NULL)
            return NULL;
        o->inum = ip->inum;
        for (word i = 0; i < SEGMENTS; i++)
            o->size[i] = size[i];
    }
    if (o->ip == NULL)
        o->ip = idup(ip);
    if (promise(o, o->tables + o->pages) < 0) {
        object_put(o);
        return NULL;
    }
    return o;
}

/* The object of the file ip, of which end pages may be mapped now, held for
   the caller. Returns NULL without memory. */
struct object *object_file(struct inode *ip, word end) {
    struct object *o = ip->mapped;
    if (o != NULL) {
        o->holds++;
    } else {
        o = object_new(MAPPED, end);
        if (o == NULL)
            return NULL;
        o->ip = idup(ip);
        ip->mapped = o;
    }
    word tables = (end + PER_TABLE - 1) / PER_TABLE;
    if (tables < o->tables)
        tables = o->tables;
    if (promise(o, tables + end) < 0) {
        object_put(o);
        return NULL;
    }
    while (o->tables < tables) {
        o->table[o->tables] = kalloc();
        o->tables++;
    }
    if (end > o->pages)
        o->pages = end;
    return o;
}

/* An object of n pages of zeros, held for the caller. Returns NULL without
   memory. */
struct object *object_memory(word n) {
    struct object *o = object_new(MEMORY, n);
    if (o != NULL && promise(o, o->tables + n) < 0) {
        object_put(o);
        return NULL;
    }
    return o;
}

/* Reads the n trytes that the file holds from octet off on to the page at
   dst, and fills the rest with zeros. Returns 0, or −EIO, also if two octets
   hold no tryte.

   This loop runs for every tryte of every page that a program touches first,
   so the pair of octets is decoded inline. */
static word load(struct inode *ip, tryte *dst, word off, word n) {
    /* The buffer starts as far from a word boundary as the file's octet off
       is from the start of a block, which is a word boundary: readi then
       copies a word at a time. */
    tryte *buf = octets + ((off - (word)octets) % 3 + 3) % 3;
    if (readi(ip, 0, (word)buf, off, 2 * n) != 2 * n)
        return -EIO;
    const tryte *src = buf;
    for (tryte *end = dst + n; dst < end; src = src + 2) {
        /* Two's complement in 16 bits: 0…9841 stand for themselves,
           55695…65535 for −9841…−1. */
        word v = (word)src[0] + 256 * (word)src[1];
        if (v > 9841) {
            if (v < 55695)
                return -EIO;
            v = v - 65536;
        }
        *dst++ = (tryte)v;
    }
    if (n < PAGE)
        memset_t(dst, 0, PAGE - n);
    return 0;
}

/* Page k of a program: those of its segments follow one another, and so do
   their trytes in the file. */
static word load_program(struct object *o, word k, word page) {
    word off = EXEC_HEADER;
    word i = 0;
    while (k * PAGE >= o->size[i]) {
        k = k - (o->size[i] + PAGE - 1) / PAGE;
        off = off + 2 * o->size[i];
        i++;
    }
    word n = o->size[i] - k * PAGE;
    return load(o->ip, (tryte *)page, off + 2 * k * PAGE, n < PAGE ? n : PAGE);
}

/* The octets of the file in its page k: none past its end. */
static word octets_in(struct inode *ip, word k) {
    word n = ip->size - k * PAGE;
    return n < 0 ? 0 : n > PAGE ? PAGE : n;
}

static word load_file(struct object *o, word k, word page) {
    word n = octets_in(o->ip, k);
    if (n == 0 || readi(o->ip, 0, page, k * PAGE, n) != n)
        return -EIO;
    memset_t((tryte *)(page + n), 0, PAGE - n);
    return 0;
}

/* Page k of an object that is held. Returns its address; or 0, with −errno in
   *err: −EIO if the disk cannot read it, or for a page past the end of a
   file. */
word object_page(struct object *o, word k, word *err) {
    word *e = place(o, k);
    if (*e != 0)
        return *e;
    if (o->kind == MEMORY) {
        *e = kalloc();
        return *e;
    }
    word page = kalloc_raw();
    word r = o->kind == PROGRAM ? load_program(o, k, page) : load_file(o, k, page);
    if (r < 0) {
        kfree(page);
        *err = r;
        return 0;
    }
    myproc()->used.majflt++;
    *e = page;
    return page;
}

/* A mapping is about to write to page k. A file gets the block that will hold
   it, so that the page can be written back. Returns 0, or −errno. */
word object_write(struct object *o, word k) {
    if (o->kind != MAPPED)
        return 0;
    o->dirty = 1;
    return iblock(o->ip, k);
}

/* A mapping may write to the object later. */
void object_may_write(struct object *o) {
    o->writable = 1;
}

/* Whether some mapping may write to the file ip. */
word object_writing(struct inode *ip) {
    return (word)(ip->mapped != NULL && ip->mapped->writable);
}

/* Writes n pages of a mapped file back to the disk, from page first on: those
   that hold octets and differ from what is there. Returns 0; −EINVAL if some
   page holds a tryte that is no octet; or −EIO. */
word object_sync(struct object *o, word first, word n) {
    if (o->kind != MAPPED || !o->dirty)
        return 0;
    word err = 0;
    for (word k = first; k < first + n && k < o->pages; k++) {
        word page = *place(o, k);
        if (page == 0)
            continue;
        word r = iwriteback(o->ip, k, (const tryte *)page, octets_in(o->ip, k));
        if (r < 0)
            err = r;
    }
    return err;
}

/* The page in memory that holds page k of the file ip, or 0. */
word object_at(struct inode *ip, word k) {
    struct object *o = ip->mapped;
    return o == NULL || k >= o->pages ? 0 : *place(o, k);
}

/* The file ip is now size octets long, or will be: its pages past the end
   leave every space, and the rest of the last one is zeros. */
void object_truncate(struct inode *ip, word size) {
    struct object *o = ip->mapped;
    if (o == NULL)
        return;
    word first = (size + PAGE - 1) / PAGE;
    space_forget(o, first);
    free_pages(o, first);
    if (size % PAGE != 0 && object_at(ip, first - 1) != 0)
        memset_t((tryte *)(object_at(ip, first - 1) + size % PAGE), 0, PAGE - size % PAGE);
}
