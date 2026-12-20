/* vm.c: page tables (spec chapter 8) and access to user memory.

   Every address space shares the kernel half: root entry 0 is one leaf, a
   superpage that maps pages −265 720 … 265 720 to themselves (ADR-0028).
   The rest of the root table belongs to the process. The kernel touches
   user memory only by walking these tables in software, so a bad user
   pointer becomes an error, never a fault in the kernel. */
#include "kernel.h"

#define LAST_PAGE 193710244       /* the largest page of a valid address (spec §8.3) */

static word kernel_root;

/* The low n trits of x: the shift drops trits exactly, since the low trits
   of a balanced number are themselves balanced. */
static word low_trits(word x, word n) {
    return x - ((x >> n) << n);
}

/* The flags of an entry: its low 9 trits. */
static word flags_of(word e) {
    return low_trits(e, 9);
}

/* The address of the page an entry points to: the entry is 9 × address + flags. */
static word addr_of(word e) {
    return (e - flags_of(e)) / 9;
}

/* The entry for index i, in −364 … 364, of the table at address t. */
static word *entry(word t, word i) {
    return (word *)(t + 3 * (i + 364));
}

/* The index of page p at a level: trits 6 × level … 6 × level + 5. */
static word index_of(word p, word level) {
    return low_trits(p >> (6 * level), 6);
}

word satp_of(word root) {
    return SATP_MODE + root / PAGE;
}

word kvm_satp(void) {
    return satp_of(kernel_root);
}

/* The kernel's own table: the shared half and nothing else. */
void kvminit(void) {
    kernel_root = kalloc();
    *entry(kernel_root, 0) = PTE_KERNEL;
    w_satp(kvm_satp());
}

/* The level-0 entry for va, allocating tables on the way if alloc is not
   0. Returns NULL for an address outside the user half. */
word *walk(word root, word va, word alloc) {
    if (va <= 0)
        return NULL;
    word p = va / PAGE;
    if (p > LAST_PAGE || index_of(p, 2) == 0)
        return NULL;
    word t = root;
    for (word level = 2; level > 0; level--) {
        word *e = entry(t, index_of(p, level));
        if (*e == 0) {
            if (!alloc)
                return NULL;
            word page = kalloc();
            if (page == 0)
                return NULL;
            *e = 9 * page + PTE_V;
        } else if (flags_of(*e) != PTE_V) {
            return NULL;
        }
        t = addr_of(*e);
    }
    return entry(t, index_of(p, 0));
}

/* Maps the page at va to the physical page pa. Returns 0, or −1 without
   memory for a table. */
word mappage(word root, word va, word pa, word flags) {
    word *e = walk(root, va, 1);
    if (e == NULL)
        return -1;
    if (*e != 0)
        panic("mappage: already mapped");
    *e = 9 * pa + flags;
    return 0;
}

/* The physical address of the user page that holds va, or 0. */
word walkaddr(word root, word va) {
    word *e = walk(root, va, 0);
    if (e == NULL || *e == 0)
        return 0;
    return addr_of(*e);
}

/* As walkaddr, for a page the program may write. */
static word walkaddr_w(word root, word va) {
    word *e = walk(root, va, 0);
    if (e == NULL || flags_of(*e) != PTE_DATA)
        return 0;
    return addr_of(*e);
}

/* A new root table with the kernel half and an empty user half. */
word uvmcreate(void) {
    word root = kalloc();
    if (root == 0)
        return 0;
    *entry(root, 0) = PTE_KERNEL;
    return root;
}

/* Frees the user pages, their tables and the root. A table is scanned as
   an array of 729 words; index 0 of the root, the kernel half, is in the
   middle, at position 364. */
void uvmfree(word root) {
    word *r = (word *)root;
    for (word i = 0; i < 729; i++) {
        if (i == 364 || r[i] == 0)
            continue;
        word t1 = addr_of(r[i]);
        word *e1 = (word *)t1;
        for (word j = 0; j < 729; j++) {
            if (e1[j] == 0)
                continue;
            word t0 = addr_of(e1[j]);
            word *e0 = (word *)t0;
            for (word k = 0; k < 729; k++) {
                if (e0[k] != 0)
                    kfree(addr_of(e0[k]));
            }
            kfree(t0);
        }
        kfree(t1);
    }
    kfree(root);
}

/* Copies the user half of one address space into another, page by page,
   as fork needs; the pages of text, which no one writes, are shared. Returns 0, or −1 when memory runs out. */
word uvmcopy(word from, word to) {
    word *r = (word *)from;
    word *nr = (word *)to;
    for (word i = 0; i < 729; i++) {
        if (i == 364 || r[i] == 0)
            continue;
        word n1 = kalloc();
        if (n1 == 0)
            return -1;
        nr[i] = 9 * n1 + PTE_V;
        word *e1 = (word *)addr_of(r[i]);
        word *ne1 = (word *)n1;
        for (word j = 0; j < 729; j++) {
            if (e1[j] == 0)
                continue;
            word n0 = kalloc();
            if (n0 == 0)
                return -1;
            ne1[j] = 9 * n0 + PTE_V;
            word *e0 = (word *)addr_of(e1[j]);
            word *ne0 = (word *)n0;
            for (word k = 0; k < 729; k++) {
                if (e0[k] == 0)
                    continue;
                if (flags_of(e0[k]) == PTE_TEXT) {
                    /* Text is read-only: both processes use one page. */
                    kshare(addr_of(e0[k]));
                    ne0[k] = e0[k];
                    continue;
                }
                word page = kalloc();
                if (page == 0)
                    return -1;
                memmove_t((tryte *)page, (tryte *)addr_of(e0[k]), PAGE);
                ne0[k] = 9 * page + flags_of(e0[k]);
            }
        }
    }
    return 0;
}

/* Maps zeroed pages for the addresses from `from` up to `to`. Returns 0,
   or −1 when memory runs out. */
word uvmgrow(word root, word from, word to, word flags) {
    for (word va = (from + PAGE - 1) / PAGE * PAGE; va < to; va = va + PAGE) {
        word pa = kalloc();
        if (pa == 0)
            return -1;
        if (mappage(root, va, pa, flags) != 0) {
            kfree(pa);
            return -1;
        }
    }
    return 0;
}

/* Unmaps and frees the pages that held `to` … `from` − 1 and hold nothing
   below `to`. */
void uvmshrink(word root, word from, word to) {
    for (word va = (to + PAGE - 1) / PAGE * PAGE; va < from; va = va + PAGE) {
        word *e = walk(root, va, 0);
        if (e != NULL && *e != 0) {
            kfree(addr_of(*e));
            *e = 0;
        }
    }
}

/* Copies n trytes from the kernel to user address dst. Returns 0, or −1 if
   some page is not mapped and writable. */
word copyout(word root, word dst, const tryte *src, word n) {
    while (n > 0) {
        word va0 = dst / PAGE * PAGE;
        word pa0 = walkaddr_w(root, va0);
        if (pa0 == 0)
            return -1;
        word m = PAGE - (dst - va0);
        if (m > n)
            m = n;
        memmove_t((tryte *)(pa0 + (dst - va0)), src, m);
        n = n - m;
        src = src + m;
        dst = dst + m;
    }
    return 0;
}

/* Copies n trytes from user address src to the kernel. */
word copyin(word root, tryte *dst, word src, word n) {
    while (n > 0) {
        word va0 = src / PAGE * PAGE;
        word pa0 = walkaddr(root, va0);
        if (pa0 == 0)
            return -1;
        word m = PAGE - (src - va0);
        if (m > n)
            m = n;
        memmove_t(dst, (tryte *)(pa0 + (src - va0)), m);
        n = n - m;
        dst = dst + m;
        src = src + m;
    }
    return 0;
}

/* Copies a string of at most max octets, its 0 included. Returns its
   length; −1 if it is not mapped or holds a tryte that is no octet; or
   −2 if it is too long. */
word copyinstr(word root, char *dst, word src, word max) {
    word n = 0;
    while (n < max) {
        word va0 = src / PAGE * PAGE;
        word pa0 = walkaddr(root, va0);
        if (pa0 == 0)
            return -1;
        char *p = (char *)(pa0 + (src - va0));
        word left = PAGE - (src - va0);
        while (left > 0 && n < max) {
            tryte t = *(tryte *)p;
            if (t < 0 || t > 255)
                return -1;
            dst[n] = *p;
            if (*p == 0)
                return n;
            n++;
            p++;
            src++;
            left--;
        }
    }
    return -2;
}
