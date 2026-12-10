/* kalloc.c: physical pages. Every free page holds, in its first word, the
   address of the next free page; kalloc takes the first and zeroes it. */
#include "kernel.h"

static word freelist;
static word nfree;

/* Frees every whole page from start to end. */
void kinit(word start, word end) {
    word pa = (start + PAGE - 1) / PAGE * PAGE;
    freelist = 0;
    nfree = 0;
    while (pa + PAGE <= end) {
        kfree(pa);
        pa = pa + PAGE;
    }
}

void kfree(word pa) {
    if (pa % PAGE != 0)
        panic("kfree");
    *(word *)pa = freelist;
    freelist = pa;
    nfree++;
}

/* A zeroed page, or 0 if none is left. */
word kalloc(void) {
    word pa = freelist;
    if (pa == 0)
        return 0;
    freelist = *(word *)pa;
    nfree--;
    word *w = (word *)pa;
    for (word i = 0; i < 729; i++)
        w[i] = 0;
    return pa;
}

word kfree_pages(void) {
    return nfree;
}
