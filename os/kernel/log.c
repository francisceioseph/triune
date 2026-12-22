/* log.c: the journal (ADR-0084). A call changes blocks in the cache only,
   and they join the open transaction. A commit writes them to the log, then
   the header, which is the moment when they all happen, and then each to its
   place. A machine that stops finds them in the log when it starts again. */
#include "kernel.h"

#define HEADER 3                  /* words of the header before the block numbers */
#define FACTOR 1000001            /* of the header's check */
#define TOO_OLD 5                 /* seconds a change may wait for a commit */

static word start;                /* the block of the header */
static word *header;              /* a page: the header, as it goes to the disk */
static word copy;                 /* a page: a block on its way from the log */
static word sequence;             /* of the last commit */

static struct buf *changed[LOGSIZE];
static word count;                /* blocks in the open transaction */
static word since;                /* when the first of them changed, in seconds */
static word depth;                /* begin_op's that wait for their end_op */

/* What the header on the disk says. */
#define EMPTY 0                   /* nothing: the log can be written over */
#define UNKNOWN 1                 /* nothing needed: a write of it failed */
#define NEEDED 2                  /* a transaction whose blocks are not all in place */
static word state;

/* The sum that tells a whole header from half of one. */
static word check_of(const word *h) {
    word sum = h[0];
    for (word i = 2; i < HEADER + h[0]; i++)
        sum = sum * FACTOR + h[i];    /* a word keeps the remainder by 3^27 */
    return sum;
}

/* Writes a header that names no transaction. Returns 0, or −EIO. */
static word empty_header(void) {
    header[0] = 0;
    header[2] = sequence;
    header[1] = check_of(header);
    word r = disk_rw(start, (word)header, 1);
    state = r < 0 ? UNKNOWN : EMPTY;
    return r;
}

/* Copies the blocks that the header names from the log to their places, and
   empties the header. Returns 0, or −EIO; it can be done again. */
static word replay(void) {
    for (word i = 0; i < header[0]; i++) {
        if (disk_rw(start + 1 + i, copy, 0) < 0 || disk_rw(header[HEADER + i], copy, 1) < 0)
            return -EIO;
    }
    return empty_header();
}

/* The blocks of the transaction are in their places: the cache may forget
   them. */
static void release(void) {
    for (word i = 0; i < count; i++) {
        changed[i]->logged = 0;
        brelse(changed[i]);
    }
    count = 0;
}

/* Finds the log at block logstart of a disk of size blocks, and does what a
   machine that stopped left in it. */
void loginit(word logstart, word size) {
    start = logstart;
    header = (word *)kalloc();
    copy = kalloc();
    if (header == NULL || copy == 0)
        panic("loginit");
    if (disk_rw(start, (word)header, 0) < 0)
        panic("cannot read the journal");
    word n = header[0];
    word whole = (word)(n > 0 && n <= LOGSIZE);
    if (whole)
        whole = (word)(header[1] == check_of(header));
    for (word i = 0; whole && i < n; i++)
        whole = (word)(header[HEADER + i] > 0 && header[HEADER + i] < size);
    if (!whole) {
        /* The next commit empties it, before it writes to the log. */
        state = UNKNOWN;
        return;
    }
    sequence = header[2];
    if (replay() < 0)
        panic("cannot write what the journal holds");
}

/* Commits the open transaction. Returns 0, or −EIO, and then the changes
   wait in the cache for the next try. */
word log_commit(void) {
    if (depth > 0)
        panic("commit inside a call");
    if (state == NEEDED) {
        if (replay() < 0)
            return -EIO;
        release();
    }
    if (count == 0)
        return 0;
    if (state == UNKNOWN && empty_header() < 0)
        return -EIO;
    for (word i = 0; i < count; i++) {
        if (disk_rw(start + 1 + i, changed[i]->data, 1) < 0)
            return -EIO;
    }
    header[0] = count;
    header[2] = sequence + 1;
    for (word i = 0; i < count; i++)
        header[HEADER + i] = changed[i]->blockno;
    header[1] = check_of(header);
    if (disk_rw(start, (word)header, 1) < 0) {
        state = UNKNOWN;
        return -EIO;
    }
    sequence++;
    state = NEEDED;
    for (word i = 0; i < count; i++) {
        /* It has happened all the same. The cache keeps the blocks, and
           begin_op lets nothing change, until replay puts them in place. */
        if (disk_rw(changed[i]->blockno, changed[i]->data, 1) < 0)
            return 0;
    }
    empty_header();
    release();
    return 0;
}

/* Commits if a change has waited too long. */
void log_tick(void) {
    if (count > 0 && now_seconds() - since >= TOO_OLD)
        log_commit();
}

/* A step that may change files begins: a commit happens before it or after
   it, not inside. Inside another it is part of that one. Returns 0; or −EIO
   if the disk lets nothing change, and then no end_op follows. */
word begin_op(void) {
    if (depth == 0) {
        log_tick();
        if ((state == NEEDED || count + OPBLOCKS > LOGSIZE) && log_commit() < 0)
            return -EIO;
    }
    depth++;
    return 0;
}

void end_op(void) {
    depth--;
}

/* The block in b has changed: it goes to the disk with the transaction, and
   stays in the cache until then. */
void bwrite(struct buf *b) {
    if (depth == 0)
        panic("a change outside a call");
    if (b->logged)
        return;
    if (count == LOGSIZE)
        panic("a call too large for the journal");
    if (count == 0)
        since = now_seconds();
    b->logged = 1;
    b->refcnt++;
    changed[count] = b;
    count++;
}
