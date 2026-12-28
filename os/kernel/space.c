/* space.c: address spaces (ADR-0080). A space is a page table and a list of
   regions, which say what each address is for. A page of memory is given
   when a program first touches it: zeros, or a page of an object (object.c),
   such as an executable. After fork both processes use the same pages, and
   the first to write to one gets a copy, unless the region is shared.

   The memory that the regions may come to need is promised when they are
   made (kcommit): fork, execve, brk and mmap fail with ENOMEM, and never a
   program that touches what it was given. Only the stack asks later
   (ADR-0081). */
#include "kernel.h"

static struct space spaces[NSPACE];

/* The word of e: the page it points to, and its flags. */
#define PAGE_OF(e) (((e) - FLAGS_OF(e)) / 9)
#define FLAGS_OF(e) ((e) - (((e) >> 9) << 9))
#define PAGE_UP(a) (((a) + PAGE - 1) / PAGE * PAGE)
#define PAGES_IN(r) (((r)->end - (r)->start) / PAGE)

/* How many entries of a table from va's on are for addresses below end. */
static word run_of(word va, word end) {
    word p = va / PAGE;
    word i = p - ((p >> 6) << 6);         /* the index, −364 … 364 */
    word left = 365 - i;
    word n = (end - va) / PAGE;
    return n < left ? n : left;
}

/* A space with no regions, or NULL without memory. */
struct space *space_new(void) {
    for (word i = 0; i < NSPACE; i++) {
        struct space *s = &spaces[i];
        if (s->ref != 0)
            continue;
        s->root = uvmcreate();
        if (s->root == 0)
            return NULL;
        s->ref = 1;
        s->regions = 0;
        s->brk = 0;
        s->heap_base = 0;
        return s;
    }
    return NULL;
}

/* Pages that no table names any more, but that another hart may still find: it
   keeps what it read of a table until a fence. */
#define NLEFT 81
static word left[NLEFT];
static word nleft;

/* Makes every hart forget what it knows of the tables, and gives the pages back
   that waited for it. */
static void fence_all(void) {
    sfence_all();
    while (nleft > 0) {
        nleft--;
        kfree(left[nleft]);
    }
}

/* The same after a change to s, which mostly no other hart uses. */
static void fence(struct space *s) {
    if (nleft > 0 || hart_elsewhere(s))
        fence_all();
    else
        sfence();
}

static void leave_page(word pa) {
    if (nleft == NLEFT)
        fence_all();
    left[nleft] = pa;
    nleft++;
}

/* Gives back the pages of start … end − 1. */
static void unmap(struct space *s, word start, word end) {
    word used = hart_elsewhere(s);
    while (start < end) {
        word n = run_of(start, end);
        word *e = walk(s->root, start, 0);
        for (word i = 0; i < n && e != NULL; i++) {
            if (e[i] != 0) {
                word pa = PAGE_OF(e[i]);
                e[i] = 0;
                if (used)
                    leave_page(pa);
                else
                    kfree(pa);
            }
        }
        start = start + n * PAGE;
    }
}

/* Makes the tables for start … end − 1, so that a fault needs none. Returns
   0, or −ENOMEM. */
static word tables(struct space *s, word start, word end) {
    while (start < end) {
        if (walk(s->root, start, 1) == NULL)
            return -ENOMEM;
        start = start + run_of(start, end) * PAGE;
    }
    return 0;
}

/* The index of the first region that ends after va: the one that holds va,
   if there is one. */
static word region_after(struct space *s, word va) {
    word i = 0;
    while (i < s->regions && s->region[i].end <= va)
        i++;
    return i;
}

static struct region *region_at(struct space *s, word va) {
    word i = region_after(s, va);
    return i < s->regions && s->region[i].start <= va ? &s->region[i] : NULL;
}

/* Whether no region has an address in start … end − 1. */
word space_free(struct space *s, word start, word end) {
    word i = region_after(s, start);
    return i == s->regions || s->region[i].start >= end;
}

/* Puts r in the list, in the order of the addresses. */
static void insert(struct space *s, word i, const struct region *r) {
    for (word j = s->regions; j > i; j--)
        s->region[j] = s->region[j - 1];
    s->region[i] = *r;
    s->regions++;
}

static void delete(struct space *s, word i) {
    s->regions--;
    for (word j = i; j < s->regions; j++)
        s->region[j] = s->region[j + 1];
}

/* A region of zeros that only this process uses. */
struct region region_of_zeros(word start, word end) {
    struct region r;
    r.start = start;
    r.end = end;
    r.flags = PTE_DATA;
    r.object = NULL;
    r.first = 0;
    r.shared = 0;
    r.may_write = 1;
    r.owned = 0;
    return r;
}

/* Adds region r, whose addresses must be free. A space that may write to the
   pages, and does not share them, is promised a copy of each. The region
   holds its object from then on. Returns 0, or −ENOMEM. */
word space_add(struct space *s, const struct region *given) {
    struct region r = *given;
    if (r.start == r.end)
        return 0;
    if (!r.shared && (r.object == NULL || r.flags == PTE_DATA))
        r.owned = 1;
    /* The promise comes first: one that is refused must not leave tables. */
    if (s->regions == NREGION || (r.owned && kcommit(PAGES_IN(&r)) < 0))
        return -ENOMEM;
    if (tables(s, r.start, r.end) < 0) {
        if (r.owned)
            kuncommit(PAGES_IN(&r));
        return -ENOMEM;
    }
    if (r.object != NULL)
        object_hold(r.object);
    insert(s, region_after(s, r.start), &r);
    return 0;
}

/* Takes region i away, writing back a file that it shares. */
static void take_away(struct space *s, word i) {
    struct region *r = &s->region[i];
    unmap(s, r->start, r->end);
    if (r->owned)
        kuncommit(PAGES_IN(r));
    struct object *o = r->object;
    if (o != NULL) {
        if (r->shared)
            object_sync(o, r->first, PAGES_IN(r));
        object_put(o);
    }
    delete(s, i);
}

/* Lets go of a space; the last to do so frees it. It must not be the one
   that satp names. */
void space_put(struct space *s) {
    if (s->ref > 1) {
        s->ref--;
        return;
    }
    while (s->regions > 0)
        take_away(s, s->regions - 1);
    uvmfree(s->root);
    s->ref = 0;
}

/* A copy of a space, as fork needs. Both use the same pages, which neither
   may write until space_fault gives it its own, but for those that they
   share. Returns NULL without memory. */
struct space *space_fork(struct space *s) {
    struct space *n = space_new();
    if (n == NULL)
        return NULL;
    n->brk = s->brk;
    n->heap_base = s->heap_base;
    for (word i = 0; i < s->regions; i++) {
        struct region *r = &s->region[i];
        if (space_add(n, r) < 0) {
            space_put(n);
            fence(s);
            return NULL;
        }
        word va = r->start;
        while (va < r->end) {
            word k = run_of(va, r->end);
            word *from = walk(s->root, va, 0);
            word *to = walk(n->root, va, 0);
            for (word j = 0; j < k; j++) {
                word e = from[j];
                if (e == 0)
                    continue;
                if (FLAGS_OF(e) == PTE_DATA && !r->shared) {
                    e = e - PTE_DATA + PTE_READ;
                    from[j] = e;
                }
                kshare(PAGE_OF(e));
                to[j] = e;
            }
            va = va + k * PAGE;
        }
    }
    fence(s);                     /* the pages that s could write */
    return n;
}

/* Whether r is zeros that only this process uses, and may be written. */
static word is_plain(struct region *r) {
    return (word)(r->object == NULL && r->flags == PTE_DATA);
}

/* Makes the stack reach down to the page of va, if that is above its limit:
   programs need not say how much stack they want, and a function may touch
   the far end of its frame first. The tables are there, since all of the
   stack that there may be is in one. Returns the region of va, or NULL. */
static struct region *grow_stack(struct space *s, word va) {
    if (va < STACK_LOW || va >= STACK_TOP)
        return NULL;
    word i = region_after(s, va);
    if (i == s->regions)
        return NULL;
    struct region *r = &s->region[i];
    word start = va / PAGE * PAGE;
    if (is_plain(r)) {
        if (kcommit((r->start - start) / PAGE) < 0)
            return NULL;
        r->start = start;
        return r;
    }
    struct region more = region_of_zeros(start, r->start);
    return space_add(s, &more) < 0 ? NULL : region_at(s, va);
}

/* A copy of the page at pa. */
static word copy_page(word pa) {
    word page = kalloc_raw();
    memmove_t((tryte *)page, (tryte *)pa, PAGE);
    return page;
}

/* The flags for a page of r that others may hold: a write to it faults
   first. */
static word cautious(struct region *r) {
    return r->flags == PTE_DATA ? PTE_READ : r->flags;
}

/* Makes the page of va usable for an access: ACCESS_READ, ACCESS_WRITE or
   ACCESS_FETCH. Returns 0; −EFAULT if the program may not do it, or its stack
   cannot grow; or −EIO if there is no such page: the disk cannot read it, or
   the file ends before it. */
word space_fault(struct space *s, word va, word access) {
    struct region *r = region_at(s, va);
    if (r == NULL)
        r = grow_stack(s, va);
    if (r == NULL || r->flags == PTE_HELD || (access == ACCESS_WRITE && r->flags != PTE_DATA)
        || (access == ACCESS_FETCH && r->flags != PTE_TEXT))
        return -EFAULT;
    word *e = walk(s->root, va, 0);
    struct proc *p = myproc();
    word reads = p->used.majflt;
    word k = r->first + (va - r->start) / PAGE;
    if (*e == 0 && r->object == NULL) {
        *e = 9 * kalloc() + r->flags;
    } else if (*e == 0) {
        word err = 0;
        word pa = object_page(r->object, k, &err);
        if (pa == 0)
            return err;
        kshare(pa);
        *e = 9 * pa + cautious(r);
    }
    if (access == ACCESS_WRITE && FLAGS_OF(*e) != PTE_DATA) {
        word pa = PAGE_OF(*e);
        if (r->shared) {
            if (object_write(r->object, k) < 0)
                return -EIO;
            *e = 9 * pa + PTE_DATA;
        } else if (kholders(pa) == 1) {
            *e = 9 * pa + PTE_DATA;
        } else {
            *e = 9 * copy_page(pa) + PTE_DATA;
            kfree(pa);
        }
    }
    if (p->used.majflt == reads)
        p->used.minflt++;
    fence(s);
    return 0;
}

/* What names the word at va for all who may see it: the object of its region and
   where it is there, if they share it, or else the space and va. Returns −EFAULT
   if there is none. */
word space_place(struct space *s, word va, void **base, word *at) {
    struct region *r = region_at(s, va);
    if (r == NULL)
        return -EFAULT;
    *base = s;
    *at = va;
    if (r->shared && r->object != NULL) {
        *base = r->object;
        *at = r->first * PAGE + va - r->start;
    }
    return 0;
}

/* The page that holds user address va, for a read or a write by the kernel;
   or 0 if the program may not do it. */
word space_page(struct space *s, word va, word access) {
    word *e = walk(s->root, va, 0);
    if (e == NULL)
        return 0;
    word flags = FLAGS_OF(*e);
    if (*e == 0 || flags == PTE_HELD || (access == ACCESS_WRITE && flags != PTE_DATA)) {
        if (space_fault(s, va, access) < 0)
            return 0;
    }
    return PAGE_OF(*e);
}

/* Moves the end of the heap to want. Returns 0, or −ENOMEM. */
word space_brk(struct space *s, word want) {
    word old = PAGE_UP(s->brk);
    word end = PAGE_UP(want);
    if (end > old) {
        if (!space_free(s, old, end))
            return -ENOMEM;
        word i = region_after(s, old - 1);
        struct region *r = &s->region[i];
        if (i < s->regions && r->end == old && is_plain(r)) {
            if (kcommit((end - old) / PAGE) < 0)
                return -ENOMEM;
            if (tables(s, old, end) < 0) {
                kuncommit((end - old) / PAGE);
                return -ENOMEM;
            }
            r->end = end;
        } else {
            struct region more = region_of_zeros(old, end);
            if (space_add(s, &more) < 0)
                return -ENOMEM;
        }
    } else if (end < old) {
        word r = space_unmap(s, end, old);
        if (r < 0)
            return r;
    }
    s->brk = want;
    return 0;
}

/* Makes a region end at va, if one holds it and the page before. Returns 0,
   or −ENOMEM. */
static word split(struct space *s, word va) {
    word i = region_after(s, va);
    if (i == s->regions || s->region[i].start >= va)
        return 0;
    if (s->regions == NREGION)
        return -ENOMEM;
    struct region *r = &s->region[i];
    struct region high = *r;
    high.first = r->first + (va - r->start) / PAGE;
    high.start = va;
    r->end = va;
    if (high.object != NULL)
        object_hold(high.object);
    insert(s, i + 1, &high);
    return 0;
}

/* Joins regions that touch and are alike. */
static void join(struct space *s) {
    word i = 0;
    while (i + 1 < s->regions) {
        struct region *a = &s->region[i];
        struct region *b = &s->region[i + 1];
        if (a->end == b->start && a->flags == b->flags && a->object == b->object
            && a->shared == b->shared && a->may_write == b->may_write && a->owned == b->owned
            && (a->object == NULL || a->first + PAGES_IN(a) == b->first)) {
            a->end = b->end;
            if (a->object != NULL)
                object_put(a->object);
            delete(s, i + 1);
        } else {
            i++;
        }
    }
}

/* Takes away what is in start … end − 1. Returns 0, or −ENOMEM. */
word space_unmap(struct space *s, word start, word end) {
    if (split(s, start) < 0 || split(s, end) < 0) {
        join(s);
        return -ENOMEM;
    }
    word i = region_after(s, start);
    while (i < s->regions && s->region[i].start < end)
        take_away(s, i);
    fence(s);
    return 0;
}

/* The lowest free addresses for n trytes that mmap may give, or 0. */
word space_room(struct space *s, word n) {
    word at = MMAP_LOW;
    for (word i = region_after(s, at); i < s->regions && s->region[i].start < at + n; i++)
        at = s->region[i].end;
    return at + n <= MMAP_HIGH ? at : 0;
}

/* Whether every page of start … end − 1 is in a region. */
static word is_mapped(struct space *s, word start, word end) {
    word i = region_after(s, start);
    while (start < end) {
        if (i == s->regions || s->region[i].start > start)
            return 0;
        start = s->region[i].end;
        i++;
    }
    return 1;
}

/* Gives start … end − 1 other flags. Returns 0, or −errno. */
word space_protect(struct space *s, word start, word end, word flags) {
    if (!is_mapped(s, start, end))
        return -ENOMEM;
    word err = split(s, start);
    if (err == 0)
        err = split(s, end);
    for (word i = region_after(s, start); err == 0 && i < s->regions; i++) {
        struct region *r = &s->region[i];
        if (r->start >= end)
            break;
        if (flags == PTE_DATA) {
            if (!r->may_write) {
                err = -EACCES;
                break;
            }
            if (!r->shared && !r->owned) {
                if (kcommit(PAGES_IN(r)) < 0) {
                    err = -ENOMEM;
                    break;
                }
                r->owned = 1;
            }
        }
        r->flags = flags;
        word va = r->start;
        while (va < r->end) {
            word k = run_of(va, r->end);
            word *e = walk(s->root, va, 0);
            for (word j = 0; j < k; j++) {
                if (e[j] != 0)
                    e[j] = e[j] - FLAGS_OF(e[j]) + cautious(r);
            }
            va = va + k * PAGE;
        }
    }
    join(s);
    fence(s);
    return err;
}

/* Writes the files that start … end − 1 shares back to the disk. Returns 0,
   or −errno. */
word space_sync(struct space *s, word start, word end) {
    if (!is_mapped(s, start, end))
        return -ENOMEM;
    word err = 0;
    for (word i = region_after(s, start); i < s->regions && s->region[i].start < end; i++) {
        struct region *r = &s->region[i];
        if (!r->shared)
            continue;
        word from = r->start > start ? r->start : start;
        word to = r->end < end ? r->end : end;
        word e = object_sync(r->object, r->first + (from - r->start) / PAGE, (to - from) / PAGE);
        if (e < 0)
            err = e;
    }
    return err;
}

/* The pages of object o from page first on are going away: takes them from
   every space, copies of them too, so that touching one faults. */
void space_forget(struct object *o, word first) {
    for (word i = 0; i < NSPACE; i++) {
        struct space *s = &spaces[i];
        for (word j = 0; s->ref > 0 && j < s->regions; j++) {
            struct region *r = &s->region[j];
            if (r->object != o)
                continue;
            word at = r->start + (first - r->first) * PAGE;
            unmap(s, at > r->start ? at : r->start, r->end);
        }
    }
    fence_all();
}

/* The pages of s, whether they are there yet or not. */
word space_size(struct space *s) {
    word n = 0;
    for (word i = 0; i < s->regions; i++)
        n = n + (s->region[i].end - s->region[i].start) / PAGE;
    return n;
}
