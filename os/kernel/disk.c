/* disk.c: the disk driver (spec §9.8). A transfer moves one block between
   the disk and a page of RAM by DMA.

   While a process waits for one, the kernel is its own (ADR-0087): others
   run their programs, but none goes on in the kernel until the waiter leaves
   it or sleeps for something else. So nothing that the kernel holds changes
   under a call that reads the disk, and the file system needs no other
   lock. */
#include "kernel.h"

#define BLOCK ((volatile word *)(word)-10935)
#define ADDRESS ((volatile word *)(word)-10932)
#define COMMAND ((volatile word *)(word)-10929)
#define STATUS ((volatile word *)(word)-10926)
#define COUNT ((volatile word *)(word)-10923)

struct thread *disk_waiter;       /* the thread that waits for the disk */
static word finished;             /* what STATUS was at the end of its transfer */

word disk_blocks(void) {
    return *COUNT;
}

/* The interrupt of the disk: its transfer has ended. */
void diskintr(void) {
    word status = *STATUS;
    if (status == 0)
        return;
    *STATUS = 0;
    finished = status;
    wakeup(&finished);
}

/* Reads block `block` into the page at pa, or writes the page to it. The
   current process sleeps meanwhile; without one, when the machine starts or
   has nothing to run, the kernel waits by reading STATUS. Returns 0, or −EIO
   if the disk could not. */
word disk_rw(word block, word pa, word write) {
    *BLOCK = block;
    *ADDRESS = pa;
    if (write)
        *COMMAND = -1;
    else
        *COMMAND = 1;
    word status = *STATUS;
    if (status == 0 && myproc() != NULL) {
        if (write)
            myproc()->used.writes++;
        else
            myproc()->used.reads++;
        finished = 0;
        disk_waiter = mythread();
        while (finished == 0)     /* a signal wakes it too */
            sleep(&finished);
        disk_waiter = NULL;
        status = finished;
    } else {
        while (status == 0)
            status = *STATUS;
        *STATUS = 0;
    }
    return status == 1 ? 0 : -EIO;
}
