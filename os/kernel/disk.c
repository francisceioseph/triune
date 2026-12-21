/* disk.c: the disk driver (spec §9.8). A transfer moves one block between
   the disk and a page of RAM by DMA. The driver waits for STATUS by
   reading it: the file system then runs each call to completion, as
   MINIX's file system server does, and needs no locks. */
#include "kernel.h"

#define BLOCK ((volatile word *)(word)-10935)
#define ADDRESS ((volatile word *)(word)-10932)
#define COMMAND ((volatile word *)(word)-10929)
#define STATUS ((volatile word *)(word)-10926)
#define COUNT ((volatile word *)(word)-10923)

word disk_blocks(void) {
    return *COUNT;
}

/* Reads block `block` into the page at pa, or writes the page to it.
   Returns 0, or −EIO if the disk could not. */
word disk_rw(word block, word pa, word write) {
    *BLOCK = block;
    *ADDRESS = pa;
    if (write)
        *COMMAND = -1;
    else
        *COMMAND = 1;
    word status;
    do {
        status = *STATUS;
    } while (status == 0);
    *STATUS = 0;
    return status == 1 ? 0 : -EIO;
}
