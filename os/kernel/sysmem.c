/* sysmem.c: the system calls about memory (ADR-0080, ADR-0082). */
#include "kernel.h"

#define PROT_WRITE 2
#define PROT_EXEC 4
#define MAP_SHARED 1
#define MAP_PRIVATE 2
#define MAP_FIXED 16
#define MAP_ANONYMOUS 32
#define MS_ASYNC 1
#define MS_INVALIDATE 2
#define MS_SYNC 4

/* brk(addr): moves the end of the heap to addr, and returns the end, which
   stays where it was if addr is 0 or cannot be reached. */
word sys_brk(void) {
    struct space *s = myproc()->space;
    word want = arg(0);
    if (want >= s->heap_base && want <= BRK_TOP)
        space_brk(s, want);
    return s->brk;
}

/* The flags of pages with protection prot, or −errno. A page is never both
   written and executed. */
static word flags_for(word prot) {
    if (prot < 0 || prot > 7)
        return -EINVAL;
    word write = (word)(prot / PROT_WRITE % 2);
    if (prot >= PROT_EXEC)
        return write ? -ENOTSUP : PTE_TEXT;
    if (write)
        return PTE_DATA;
    return prot == 0 ? PTE_HELD : PTE_READ;
}

/* The addresses that arguments 0 and 1 name, of whole pages where a program
   may have them. Returns 0, or −EINVAL. */
static word argrange(word *start, word *end) {
    word at = arg(0);
    word n = arg(1);
    if (at % PAGE != 0 || at < USER_BASE || at >= STACK_TOP || n <= 0 || n > STACK_TOP - at)
        return -EINVAL;
    *start = at;
    *end = at + (n + PAGE - 1) / PAGE * PAGE;
    return 0;
}

/* The object for a mapping of n pages of the file of descriptor fd from page
   first on, held; or NULL, with −errno in *err. */
static struct object *map_file(word fd, word first, word n, struct region *r, word *err) {
    struct file *f = fd >= 0 && fd < NOFILE ? myproc()->ofile[fd] : NULL;
    *err = 0;
    if (f == NULL)
        *err = -EBADF;
    else if (f->type != FD_INODE || f->ip->type != T_FILE)
        *err = -ENODEV;
    else if (!f->readable || (r->shared && r->flags == PTE_DATA && !f->writable))
        *err = -EACCES;
    else if (n > MAXMAP - first)
        *err = -EINVAL;
    if (*err != 0)
        return NULL;
    struct object *o = object_file(f->ip, first + n);
    if (o == NULL) {
        *err = -ENOMEM;
        return NULL;
    }
    r->may_write = (word)(!r->shared || f->writable);
    if (r->shared && f->writable)
        object_may_write(o);
    return o;
}

/* mmap(addr, length, prot, flags, fd, offset), whose sixth argument is in
   t0. */
word sys_mmap(void) {
    struct space *s = myproc()->space;
    word n = arg(1);
    word flags = arg(3);
    word offset = mythread()->tf.t0;
    word kind = flags % 4;
    word fixed = flags / MAP_FIXED % 2;
    word anonymous = flags / MAP_ANONYMOUS % 2;
    word mode = flags_for(arg(2));
    if (mode < 0)
        return mode;
    if (flags != kind + fixed * MAP_FIXED + anonymous * MAP_ANONYMOUS
        || (kind != MAP_SHARED && kind != MAP_PRIVATE) || n <= 0 || n > STACK_TOP)
        return -EINVAL;
    if (!anonymous && (offset < 0 || offset % PAGE != 0 || offset >= MAXMAP * PAGE))
        return -EINVAL;
    word pages = (n + PAGE - 1) / PAGE;
    word start = 0;
    word end = 0;
    if (fixed && (argrange(&start, &end) < 0 || end > MMAP_HIGH))
        return -EINVAL;
    struct region r = region_of_zeros(0, 0);
    r.flags = mode;
    r.shared = (word)(kind == MAP_SHARED);
    word err = 0;
    if (!anonymous) {
        r.first = offset / PAGE;
        r.object = map_file(arg(4), r.first, pages, &r, &err);
        if (r.object == NULL)
            return err;
    } else if (r.shared) {
        r.object = object_memory(pages);
        if (r.object == NULL)
            return -ENOMEM;
    }
    if (fixed)
        err = space_unmap(s, start, end);
    else
        start = space_room(s, pages * PAGE);
    r.start = start;
    r.end = start + pages * PAGE;
    if (err == 0 && (start == 0 || space_add(s, &r) < 0))
        err = -ENOMEM;
    if (r.object != NULL)
        object_put(r.object);     /* the region holds it */
    return err < 0 ? err : start;
}

word sys_munmap(void) {
    word start, end;
    if (argrange(&start, &end) < 0)
        return -EINVAL;
    return space_unmap(myproc()->space, start, end);
}

word sys_mprotect(void) {
    word start, end;
    word flags = flags_for(arg(2));
    if (flags < 0)
        return flags;
    if (argrange(&start, &end) < 0)
        return -EINVAL;
    return space_protect(myproc()->space, start, end, flags);
}

/* msync puts the pages in the open transaction; MS_SYNC commits it. */
word sys_msync(void) {
    word start, end;
    word flags = arg(2);
    if (flags < 0 || flags > MS_ASYNC + MS_INVALIDATE + MS_SYNC
        || (flags % 2 == MS_ASYNC && flags >= MS_SYNC) || argrange(&start, &end) < 0)
        return -EINVAL;
    word r = space_sync(myproc()->space, start, end);
    word err = flags >= MS_SYNC ? log_commit() : 0;
    return r < 0 ? r : err;
}
