/* locks.c: locks on parts of a file, as advice (ADR-0126): fcntl with F_SETLK and
   those like it. A lock is of a process, and goes when that process closes any
   descriptor of the file, as POSIX has it; or, with F_OFD_, of an open file, and goes
   with its last descriptor. Many may have a shared one, F_RDLCK, on the same octets,
   and one alone an exclusive one, F_WRLCK. */
#include "kernel.h"

#define F_RDLCK 0
#define F_WRLCK 1
#define F_UNLCK 2
#define NLOCKS 81
#define FLOCK 24                  /* octets of a struct flock */
#define FOREVER 3812798742493     /* (3^27 − 1) / 2: the end of a file that grows */

struct lock {
    struct inode *ip;             /* NULL in a free one */
    word type, start, end;        /* the first octet and the last */
    void *owner;                  /* a struct proc or a struct file */
    word pid;                     /* or −1 */
};
static struct lock locks[NLOCKS];
static word some;                 /* whether there may be any, which is rare */
static word lock_chan;

/* What a process waits for: to find those that wait for each other. */
static struct lock wanted[NPROC];

static struct lock *lock_new(void) {
    some = 1;
    for (word i = 0; i < NLOCKS; i++) {
        if (locks[i].ip == NULL)
            return &locks[i];
    }
    return NULL;
}

/* A lock of another that l cannot be beside, or NULL. */
static struct lock *in_the_way(const struct lock *l) {
    for (word i = 0; i < NLOCKS; i++) {
        struct lock *k = &locks[i];
        if (k->ip == l->ip && k->owner != l->owner && k->start <= l->end && l->start <= k->end
            && l->type != F_UNLCK && (k->type == F_WRLCK || l->type == F_WRLCK))
            return k;
    }
    return NULL;
}

/* Whether who has k waits, maybe through others, for one that owner has. */
static word round_about(const struct lock *k, const void *owner) {
    for (word steps = 0; k != NULL && steps < NPROC; steps++) {
        const struct lock *next = NULL;
        for (word i = 0; i < NPROC; i++) {
            if (wanted[i].ip != NULL && wanted[i].owner == k->owner)
                next = &wanted[i];
        }
        if (next == NULL)
            return 0;
        k = in_the_way(next);
        if (k != NULL && k->owner == owner)
            return 1;
    }
    return 0;
}

/* Puts l in the place of what its owner has on the same octets, and joins it with
   those of its kind that touch it. */
static word lock_put(struct lock *l) {
    /* One may be cut in two, and the new one needs a place. */
    word room = 0;
    for (word i = 0; i < NLOCKS; i++)
        room = room + (word)(locks[i].ip == NULL);
    if (room < 2)
        return -ENOLCK;
    for (word i = 0; i < NLOCKS; i++) {
        struct lock *k = &locks[i];
        if (k->ip != l->ip || k->owner != l->owner || k == l)
            continue;
        if (k->type == l->type && k->start <= l->end + 1 && l->start <= k->end + 1) {
            if (k->start < l->start)
                l->start = k->start;
            if (k->end > l->end)
                l->end = k->end;
            k->ip = NULL;
            continue;
        }
        if (k->start > l->end || l->start > k->end)
            continue;
        if (k->start < l->start && k->end > l->end) {
            struct lock *after = lock_new();
            *after = *k;
            after->start = l->end + 1;
            k->end = l->start - 1;
        } else if (k->start < l->start)
            k->end = l->start - 1;
        else if (k->end > l->end)
            k->start = l->end + 1;
        else
            k->ip = NULL;
    }
    if (l->type != F_UNLCK)
        *lock_new() = *l;
    wakeup(&lock_chan);
    return 0;
}

/* fcntl with a lock at user address addr: get, F_GETLK, writes there one that is in
   its way, or F_UNLCK; otherwise sets it, and waits if there is one with wait. */
word lock_call(struct file *f, word addr, word get, word wait, word of_file) {
    tryte rec[FLOCK];
    struct proc *p = myproc();
    if (copyin(p->space, rec, addr, FLOCK) < 0)
        return -EFAULT;
    if (f->type != FD_INODE)
        return -EINVAL;
    struct lock l;
    l.ip = f->ip;
    l.type = octets_value(rec, 2);
    word whence = octets_value(rec + 2, 2);
    l.start = octets_value(rec + 8, 8);
    word n = octets_value(rec + 16, 8);
    l.owner = of_file ? (void *)f : (void *)p;
    l.pid = of_file ? -1 : p->pid;
    if (l.type < F_RDLCK || l.type > (get && !of_file ? F_WRLCK : F_UNLCK) || whence < 0 || whence > 2
        || (of_file && octets_value(rec + 4, 4) != 0))
        return -EINVAL;
    word from = whence == 1 ? f->off : whence == 2 ? f->ip->size : 0;
    if (l.start > FOREVER - from)
        return -EOVERFLOW;
    l.start = l.start + from;
    if (n < 0) {                  /* the octets before it */
        l.end = l.start - 1;
        l.start = l.start + n;
    } else if (n == 0)
        l.end = FOREVER - 1;
    else if (n - 1 > FOREVER - 1 - l.start)
        return -EOVERFLOW;
    else
        l.end = l.start + n - 1;
    if (l.start < 0)
        return -EINVAL;
    if (get) {
        struct lock *k = in_the_way(&l);
        set_octets(rec, k == NULL ? (word)F_UNLCK : k->type, 2);
        if (k != NULL) {
            set_octets(rec + 2, 0, 2);
            set_octets(rec + 4, k->pid, 4);
            set_octets(rec + 8, k->start, 8);
            set_octets(rec + 16, k->end == FOREVER - 1 ? 0 : k->end - k->start + 1, 8);
        }
        return copyout(p->space, addr, rec, FLOCK) < 0 ? -EFAULT : 0;
    }
    if ((l.type == F_RDLCK && !f->readable) || (l.type == F_WRLCK && !f->writable))
        return -EBADF;
    struct lock *k;
    while (l.type != F_UNLCK && (k = in_the_way(&l)) != NULL) {
        if (!wait)
            return -EAGAIN;
        if (!of_file && round_about(k, p))
            return -EDEADLK;
        if (interrupted())
            return -ERESTART;
        struct lock *w = NULL;
        for (word i = 0; i < NPROC && !of_file && w == NULL; i++) {
            if (wanted[i].ip == NULL)
                w = &wanted[i];
        }
        if (w != NULL)
            *w = l;
        sleep(&lock_chan);
        if (w != NULL)
            w->ip = NULL;
    }
    return lock_put(&l);
}

/* All of owner's locks go: those on ip, or on every file if it is NULL. */
void lock_drop(void *owner, struct inode *ip) {
    if (!some)
        return;
    some = 0;
    for (word i = 0; i < NLOCKS; i++) {
        if (locks[i].ip != NULL && locks[i].owner == owner && (ip == NULL || locks[i].ip == ip)) {
            locks[i].ip = NULL;
            wakeup(&lock_chan);
        } else if (locks[i].ip != NULL)
            some = 1;
    }
}
