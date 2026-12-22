/* space.c: address spaces (ADR-0080). A space is a page table and a list of
   regions, which say what each address is for. A page of memory is given
   when a program first touches it: zeros, or a page of an executable, which
   object.c keeps. After fork both processes use the same pages, and the
   first to write to one gets a copy.

   The memory that the regions may come to need is promised when they are
   made (kcommit): fork, execve and brk fail with ENOMEM, and never a program
   that touches what it was given. */
#include "kernel.h"

static struct space spaces[NSPACE];

/* The word of e: the page it points to, and its flags. */
#define PAGE_OF(e) (((e) - FLAGS_OF(e)) / 9)
#define FLAGS_OF(e) ((e) - (((e) >> 9) << 9))
#define PAGES(n) (((n) + PAGE - 1) / PAGE)

/* The pages promised for a region: a program may write to all of them, and
   then none is shared. */
static word promised(struct region *r) {
    return r->flags == PTE_DATA ? (r->end - r->start) / PAGE : 0;
}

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
        s->heap = 0;
        s->stack = -1;
        return s;
    }
    return NULL;
}

/* Gives back the pages of start … end − 1. */
static void unmap(struct space *s, word start, word end) {
    while (start < end) {
        word n = run_of(start, end);
        word *e = walk(s->root, start, 0);
        for (word i = 0; i < n && e != NULL; i++) {
            if (e[i] != 0) {
                kfree(PAGE_OF(e[i]));
                e[i] = 0;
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

/* Adds a region of whole pages: of an executable from page first of object
   on, or of zeros if object is NULL. The space holds the object from then
   on. Returns 0, or −ENOMEM. */
word space_add(struct space *s, word start, word end, word flags, struct object *object, word first) {
    if (s->regions == NREGION || tables(s, start, end) < 0)
        return -ENOMEM;
    struct region *r = &s->region[s->regions];
    r->start = start;
    r->end = end;
    r->flags = flags;
    r->object = object;
    r->first = first;
    if (kcommit(promised(r)) < 0)
        return -ENOMEM;
    if (object != NULL && object_hold(object) < 0) {
        kuncommit(promised(r));
        return -ENOMEM;
    }
    s->regions++;
    return 0;
}

/* Lets go of a space; the last to do so frees it. It must not be the one
   that satp names. */
void space_put(struct space *s) {
    s->ref--;
    if (s->ref > 0)
        return;
    for (word i = 0; i < s->regions; i++) {
        struct region *r = &s->region[i];
        unmap(s, r->start, r->end);
        kuncommit(promised(r));
        if (r->object != NULL)
            object_put(r->object);
    }
    uvmfree(s->root);
}

/* A copy of a space, as fork needs. Both use the same pages, which neither
   may write until space_fault gives it its own. Returns NULL without
   memory. */
struct space *space_fork(struct space *s) {
    struct space *n = space_new();
    if (n == NULL)
        return NULL;
    n->brk = s->brk;
    n->heap_base = s->heap_base;
    n->heap = s->heap;
    n->stack = s->stack;
    for (word i = 0; i < s->regions; i++) {
        struct region *r = &s->region[i];
        if (space_add(n, r->start, r->end, r->flags, r->object, r->first) < 0) {
            space_put(n);
            sfence();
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
                if (FLAGS_OF(e) == PTE_DATA) {
                    e = e - PTE_DATA + PTE_READ;
                    from[j] = e;
                }
                kshare(PAGE_OF(e));
                to[j] = e;
            }
            va = va + k * PAGE;
        }
    }
    sfence();                     /* the pages that s could write */
    return n;
}

static struct region *region_at(struct space *s, word va) {
    for (word i = 0; i < s->regions; i++) {
        struct region *r = &s->region[i];
        if (va >= r->start && va < r->end)
            return r;
    }
    return NULL;
}

/* Makes the stack reach down to the page of va, if that is above its limit:
   programs need not say how much stack they want, and a function may touch
   the far end of its frame first. The tables are there, since all of the
   stack that there may be is in one. Returns the stack's region, or NULL. */
static struct region *grow_stack(struct space *s, word va) {
    if (s->stack < 0 || va < STACK_LOW || va >= STACK_TOP)
        return NULL;
    struct region *r = &s->region[s->stack];
    word start = va / PAGE * PAGE;
    if (kcommit((r->start - start) / PAGE) < 0)
        return NULL;
    r->start = start;
    return r;
}

/* A copy of the page at pa. */
static word copy_page(word pa) {
    word page = kalloc_raw();
    memmove_t((tryte *)page, (tryte *)pa, PAGE);
    return page;
}

/* Makes the page of va usable for an access: ACCESS_READ, ACCESS_WRITE or
   ACCESS_FETCH. Returns 0; −EFAULT if the program may not do it, or its stack
   cannot grow; or −EIO if
   its executable cannot be read. */
word space_fault(struct space *s, word va, word access) {
    struct region *r = region_at(s, va);
    if (r == NULL)
        r = grow_stack(s, va);
    if (r == NULL || (access == ACCESS_WRITE && r->flags != PTE_DATA)
        || (access == ACCESS_FETCH && r->flags != PTE_TEXT))
        return -EFAULT;
    word *e = walk(s->root, va, 0);
    struct proc *p = myproc();
    word reads = p->majflt;
    if (*e == 0) {
        word pa;
        if (r->object == NULL) {
            pa = kalloc();
            *e = 9 * pa + PTE_DATA;
        } else {
            word err = 0;
            pa = object_page(r->object, r->first + (va - r->start) / PAGE, &err);
            if (pa == 0)
                return err;
            if (access == ACCESS_WRITE) {
                /* What was just read may be dropped only when no space
                   holds the object, so pa stays. */
                *e = 9 * copy_page(pa) + PTE_DATA;
            } else {
                kshare(pa);
                *e = 9 * pa + (r->flags == PTE_TEXT ? PTE_TEXT : PTE_READ);
            }
        }
    } else if (access == ACCESS_WRITE && FLAGS_OF(*e) != PTE_DATA) {
        word pa = PAGE_OF(*e);
        if (kholders(pa) == 1) {
            *e = 9 * pa + PTE_DATA;
        } else {
            *e = 9 * copy_page(pa) + PTE_DATA;
            kfree(pa);
        }
    }
    if (p->majflt == reads)
        p->minflt++;
    sfence();
    return 0;
}

/* The page that holds user address va, for a read or a write by the kernel;
   or 0 if the program may not do it. */
word space_page(struct space *s, word va, word access) {
    word *e = walk(s->root, va, 0);
    if (e == NULL)
        return 0;
    if (*e == 0 || (access == ACCESS_WRITE && FLAGS_OF(*e) != PTE_DATA)) {
        if (space_fault(s, va, access) < 0)
            return 0;
    }
    return PAGE_OF(*e);
}

/* Moves the end of the heap, the last region that execve made before the
   stack. Returns 0, or −ENOMEM. */
word space_brk(struct space *s, word want) {
    struct region *r = &s->region[s->heap];
    word end = PAGES(want) * PAGE;
    if (end < r->start)
        end = r->start;
    if (end > r->end) {
        word more = (end - r->end) / PAGE;
        if (kcommit(more) < 0)
            return -ENOMEM;
        if (tables(s, r->end, end) < 0) {
            kuncommit(more);
            return -ENOMEM;
        }
    } else if (end < r->end) {
        unmap(s, end, r->end);
        kuncommit((r->end - end) / PAGE);
        sfence();
    }
    r->end = end;
    s->brk = want;
    return 0;
}
