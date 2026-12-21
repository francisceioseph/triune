/* bio.c: the block cache. Each buffer is one page of RAM, so the disk moves
   a block straight into it. The buffers form a list from the most to the
   least recently used; bread reuses the last one that nobody holds. */
#include "kernel.h"

static struct buf bufs[NBUF];
static struct buf head;

void binit(void) {
    head.next = &head;
    head.prev = &head;
    for (word i = 0; i < NBUF; i++) {
        struct buf *b = &bufs[i];
        b->data = kalloc();
        if (b->data == 0)
            panic("binit");
        b->valid = 0;
        b->refcnt = 0;
        b->blockno = -1;
        b->next = head.next;
        b->prev = &head;
        head.next->prev = b;
        head.next = b;
    }
}

/* The buffer of block blockno, read from the disk if needed; NULL if the
   disk cannot read it. */
struct buf *bread(word blockno) {
    struct buf *b;
    if (blockno < 0)
        return NULL;
    for (b = head.next; b != &head; b = b->next) {
        if (b->blockno == blockno) {
            b->refcnt++;
            return b;
        }
    }
    for (b = head.prev; b != &head; b = b->prev) {
        if (b->refcnt == 0) {
            b->blockno = -1;
            if (disk_rw(blockno, b->data, 0) < 0)
                return NULL;
            b->blockno = blockno;
            b->refcnt = 1;
            b->valid = 1;
            return b;
        }
    }
    panic("bread: no buffers");
}

/* Writes a buffer through to the disk. Returns 0, or −EIO. */
word bwrite(struct buf *b) {
    return disk_rw(b->blockno, b->data, 1);
}

/* Releases a buffer and moves it to the front of the list. */
void brelse(struct buf *b) {
    b->refcnt--;
    if (b->refcnt == 0) {
        b->next->prev = b->prev;
        b->prev->next = b->next;
        b->next = head.next;
        b->prev = &head;
        head.next->prev = b;
        head.next = b;
    }
}
