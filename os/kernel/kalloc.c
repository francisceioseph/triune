/* kalloc.c: physical pages. Every free page holds, in its first word, the
   address of the next free page; kalloc takes the first and zeroes it.

   Each page has a count of the address spaces and kernel uses that hold
   it, so that fork can share the read-only text of a program instead of
   copying it: kfree frees a page only when the last holder lets it go.
   The counts are trytes, in the first pages of the range. */
#include "kernel.h"

static word freelist;
static word nfree;
static word base;                 /* the first page the counts cover */
static tryte *refs;               /* the count of each page from base on */

static word slot(word pa) {
    if (pa % PAGE != 0 || pa < base)
        panic("kfree");
    return (pa - base) / PAGE;
}

/* Puts the page on the free list. */
static void release(word pa) {
    refs[slot(pa)] = 0;
    *(word *)pa = freelist;
    freelist = pa;
    nfree++;
}

/* Frees every whole page from start to end, after those that hold the
   counts. */
void kinit(word start, word end) {
    word pa = (start + PAGE - 1) / PAGE * PAGE;
    word pages = (end - pa) / PAGE;
    word table = (pages + PAGE - 1) / PAGE;
    refs = (tryte *)pa;
    base = pa + table * PAGE;
    freelist = 0;
    nfree = 0;
    for (pa = base; pa + PAGE <= end; pa = pa + PAGE)
        release(pa);
}

/* Lets go of a page: it is free once no one else holds it. */
void kfree(word pa) {
    word i = slot(pa);
    if (refs[i] <= 0)
        panic("kfree: a free page");
    if (refs[i] > 1) {
        refs[i] = (tryte)(refs[i] - 1);
        return;
    }
    release(pa);
}

/* Holds a page that is already held: kfree must then be called once more
   before it is freed. */
void kshare(word pa) {
    word i = slot(pa);
    if (refs[i] <= 0 || refs[i] >= 9841)
        panic("kshare");
    refs[i] = (tryte)(refs[i] + 1);
}

/* A zeroed page, or 0 if none is left. */
word kalloc(void) {
    word pa = freelist;
    if (pa == 0)
        return 0;
    freelist = *(word *)pa;
    nfree--;
    refs[slot(pa)] = 1;
    /* 729 words, nine at a time. */
    word *w = (word *)pa;
    for (word *end = w + 729; w < end; w = w + 9) {
        w[0] = 0;
        w[1] = 0;
        w[2] = 0;
        w[3] = 0;
        w[4] = 0;
        w[5] = 0;
        w[6] = 0;
        w[7] = 0;
        w[8] = 0;
    }
    return pa;
}

word kfree_pages(void) {
    return nfree;
}
