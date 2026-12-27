/* vm.c: page tables (spec chapter 8) and access to user memory.

   Every address space shares the kernel half: root entry 0 is one leaf, a
   superpage that maps pages −265 720 … 265 720 to themselves (ADR-0028).
   Root entry −1 is a table of the kernel stacks, which all share too. The rest of
   the root table belongs to the process. The kernel touches
   user memory only by walking these tables in software, so a bad user
   pointer becomes an error, never a fault in the kernel. */
#include "kernel.h"

#define LAST_PAGE 193710244       /* the largest page of a valid address (spec §8.3) */

static word kernel_root;
static word stack_table;          /* the level-0 table of the kernel stacks */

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
    word middle = kalloc();
    stack_table = kalloc();
    *entry(kernel_root, -1) = 9 * middle + PTE_V;
    *entry(middle, 0) = 9 * stack_table + PTE_V;
    w_satp(kvm_satp());
}

/* The entry of the page at va among the kernel stacks. */
word *kstack_entry(word va) {
    return entry(stack_table, (va - KSTACKS) / PAGE - 364);
}

/* The level-0 entry for va, allocating tables on the way if alloc is not
   0. Returns NULL for an address outside root entry 1, where programs are. */
word *walk(word root, word va, word alloc) {
    if (va <= 0)
        return NULL;
    word p = va / PAGE;
    if (p > LAST_PAGE || index_of(p, 2) != 1)
        return NULL;
    word t = root;
    for (word level = 2; level > 0; level--) {
        word *e = entry(t, index_of(p, level));
        if (*e == 0) {
            if (!alloc)
                return NULL;
            if (kcommit(1) < 0)
                return NULL;
            *e = 9 * kalloc() + PTE_V;
        } else if (flags_of(*e) != PTE_V) {
            return NULL;
        }
        t = addr_of(*e);
    }
    return entry(t, index_of(p, 0));
}

/* A new root table with the kernel half and an empty user half; or 0
   without memory. */
word uvmcreate(void) {
    if (kcommit(1) < 0)
        return 0;
    word root = kalloc();
    *entry(root, 0) = PTE_KERNEL;
    *entry(root, -1) = *entry(kernel_root, -1);
    return root;
}

static void free_table(word t) {
    kfree(t);
    kuncommit(1);
}

/* Frees the tables of a space whose pages were given back. */
void uvmfree(word root) {
    /* Programs use root entry 1 alone: pages 265 721 … 797 161. */
    word e = *entry(root, 1);
    if (e != 0) {
        word *e1 = (word *)addr_of(e);
        for (word *end = e1 + 729; e1 < end; e1++) {
            if (*e1 != 0)
                free_table(addr_of(*e1));
        }
        free_table(addr_of(e));
    }
    free_table(root);
}

/* Copies n trytes from the kernel to user address dst. Returns 0, or −1 if
   the program may not write there. */
word copyout(struct space *s, word dst, const tryte *src, word n) {
    while (n > 0) {
        word va0 = dst / PAGE * PAGE;
        word pa0 = space_page(s, va0, ACCESS_WRITE);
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
word copyin(struct space *s, tryte *dst, word src, word n) {
    while (n > 0) {
        word va0 = src / PAGE * PAGE;
        word pa0 = space_page(s, va0, ACCESS_READ);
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
word copyinstr(struct space *s, char *dst, word src, word max) {
    word n = 0;
    while (n < max) {
        word va0 = src / PAGE * PAGE;
        word pa0 = space_page(s, va0, ACCESS_READ);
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
