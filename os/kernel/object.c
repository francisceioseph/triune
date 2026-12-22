/* object.c: the pages of executables in memory (ADR-0080). A file holds each
   tryte of a program in two octets (spec §12.6). A page is decoded when a
   program first touches it, and every process that runs the file uses the
   same one. The pages stay after the last process ends, until memory is
   wanted or the file is opened to be written. */
#include "kernel.h"

struct object {
    word inum;                    /* the file, or 0 for a free object */
    struct inode *ip;             /* held while a space holds the object */
    word holds;                   /* the regions that use it */
    word used;                    /* when it was last let go of */
    word text, data;              /* the trytes of its segments */
    word pages;
    word index;                   /* a page: where each page is, or 0 */
};

static struct object objects[NOBJECT];
static word now;                  /* counts the objects let go of */
static tryte octets[2 * PAGE + 2];

static struct object *find(word inum) {
    for (word i = 0; i < NOBJECT; i++) {
        if (objects[i].inum == inum)
            return &objects[i];
    }
    return NULL;
}

/* Frees the pages of an object that no space holds. */
static void drop(struct object *o) {
    word *index = (word *)o->index;
    for (word k = 0; k < o->pages; k++) {
        if (index[k] != 0)
            kfree(index[k]);
    }
    kfree(o->index);
    o->inum = 0;
}

/* Frees the object let go of the longest ago. Returns 0 if there is none. */
word object_reclaim(void) {
    struct object *old = NULL;
    for (word i = 0; i < NOBJECT; i++) {
        struct object *o = &objects[i];
        if (o->inum != 0 && o->holds == 0 && (old == NULL || o->used < old->used))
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
        if (o->inum == 0 || o->holds > 0)
            continue;
        word *index = (word *)o->index;
        n++;
        for (word k = 0; k < o->pages; k++) {
            if (index[k] != 0)
                n++;
        }
    }
    return n;
}

/* Whether a process runs the file. */
word object_busy(word inum) {
    struct object *o = find(inum);
    return (word)(o != NULL && o->holds > 0);
}

/* The file is about to change: forgets its pages, which no process uses. */
void object_forget(word inum) {
    struct object *o = find(inum);
    if (o != NULL && o->holds == 0)
        drop(o);
}

/* The object of the executable ip, whose segments have these sizes, held for
   the caller: memory that is wanted later must not take it. Returns NULL
   without memory. */
struct object *object_of(struct inode *ip, word text, word data) {
    struct object *o = find(ip->inum);
    if (o == NULL) {
        o = find(0);
        if (o == NULL) {
            if (!object_reclaim())
                return NULL;
            o = find(0);
        }
        /* For the moment the page belongs to no promise: there is one if
           some page may still be promised. */
        if (kcommit(1) < 0)
            return NULL;
        o->index = kalloc();
        kuncommit(1);
        o->inum = ip->inum;
        o->holds = 0;
        o->text = text;
        o->data = data;
        o->pages = (text + PAGE - 1) / PAGE + (data + PAGE - 1) / PAGE;
    }
    if (o->holds == 0)
        o->ip = ip;
    if (object_hold(o) < 0) {
        o->ip = NULL;
        return NULL;
    }
    return o;
}

/* One more region, or execve, uses the object. The first promises its pages. Returns 0,
   or −ENOMEM. */
word object_hold(struct object *o) {
    if (o->holds == 0) {
        if (kcommit(o->pages + 1) < 0)
            return -ENOMEM;
        idup(o->ip);
    }
    o->holds++;
    return 0;
}

void object_put(struct object *o) {
    o->holds--;
    if (o->holds > 0)
        return;
    kuncommit(o->pages + 1);
    o->used = now;
    now++;
    struct inode *ip = o->ip;
    o->ip = NULL;
    iput(ip);                     /* forgets the object if the file is gone */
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

/* Page k of an object that is held: those of the text come first, then those
   of the data. Returns its address; or 0, with −errno in *err. */
word object_page(struct object *o, word k, word *err) {
    word *index = (word *)o->index;
    if (index[k] != 0)
        return index[k];
    word texts = (o->text + PAGE - 1) / PAGE;
    word at = k * PAGE;           /* in the segment */
    word size = o->text;
    word off = EXEC_HEADER + 2 * at;
    if (k >= texts) {
        at = (k - texts) * PAGE;
        size = o->data;
        off = EXEC_HEADER + 2 * (o->text + at);
    }
    word n = size - at < PAGE ? size - at : PAGE;
    word page = kalloc_raw();
    word r = load(o->ip, (tryte *)page, off, n);
    if (r < 0) {
        kfree(page);
        *err = r;
        return 0;
    }
    myproc()->majflt++;
    index[k] = page;
    return page;
}
