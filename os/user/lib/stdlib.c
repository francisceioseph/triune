/* stdlib.c: memory allocation, exit and conversions.

   Blocks are multiples of 24 octets, a header of 24 included, so that a
   block can hold a __tword (3) and a long (8) at any multiple of 24. A
   freed block of up to SMALL octets goes to the list of its size, from
   which malloc takes it again; larger ones go to one list, searched first
   fit. New blocks are cut from the top of the heap, which sbrk grows.
   Blocks are never merged: the lists by size keep programs that make and
   free many small objects from cutting the heap into ever smaller pieces.
   Sizes are computed in words, which TRIUNE divides in one instruction,
   and not in size_t, which it divides in many (spec §11.1). */
#include <ctype.h>
#include <errno.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

struct block {
    unsigned long size;           /* octets, the header included */
    struct block *next;
    unsigned long pad;
};

typedef __tword word;

#define HEADER 24
#define GROW 4374
#define SMALL 1536                /* the largest size kept by size */

static struct block *bins[SMALL / 24 + 1];
static struct block *free_list;   /* the larger free blocks */
static char *top;                 /* the unused space at the heap's end */
static char *top_end;

/* Puts block b, of b->size octets, on its list. */
static void put(struct block *b) {
    word size = (word)b->size;
    if (size <= SMALL) {
        b->next = bins[size / 24];
        bins[size / 24] = b;
    } else {
        b->next = free_list;
        free_list = b;
    }
}

/* A block of size octets cut from the top of the heap, which grows if it
   must; NULL when memory runs out. */
static struct block *cut(word size) {
    word left = (word)(top_end - top);
    if (left < size) {
        if (left >= 48) {
            struct block *rest = (struct block *)top;
            rest->size = (unsigned long)left;
            put(rest);
        }
        word grow = size < GROW ? GROW : size;
        /* The heap starts where bss ends: align it to 24 (spec §11.6). */
        word misfit = (word)sbrk(0) % 24;
        if (misfit != 0 && sbrk((long)(24 - misfit)) == (char *)-1)
            return NULL;
        char *p = sbrk((long)grow);
        if (p == (char *)-1)
            return NULL;
        if (p != top_end)
            top = p;
        top_end = p + grow;
    }
    struct block *b = (struct block *)top;
    b->size = (unsigned long)size;
    top = top + size;
    return b;
}

void *malloc(size_t n) {
    if (n == 0)
        n = 1;
    word size = ((word)n + 23) / 24 * 24 + HEADER;
    if (size <= SMALL && bins[size / 24] != NULL) {
        struct block *b = bins[size / 24];
        bins[size / 24] = b->next;
        return (char *)b + HEADER;
    }
    if (size > SMALL) {
        struct block **link = &free_list;
        for (struct block *b = free_list; b != NULL; b = b->next) {
            word have = (word)b->size;
            if (have >= size) {
                *link = b->next;
                if (have >= size + HEADER + 24) {
                    struct block *rest = (struct block *)((char *)b + size);
                    rest->size = (unsigned long)(have - size);
                    put(rest);
                    b->size = (unsigned long)size;
                }
                return (char *)b + HEADER;
            }
            link = &b->next;
        }
    }
    struct block *b = cut(size);
    return b == NULL ? NULL : (char *)b + HEADER;
}

void free(void *p) {
    if (p == NULL)
        return;
    put((struct block *)((char *)p - HEADER));
}

void *calloc(size_t n, size_t size) {
    if (size != 0 && (word)n > (word)SIZE_MAX / (word)size) {
        errno = ENOMEM;
        return NULL;
    }
    size_t total = n * size;
    void *p = malloc(total);
    if (p != NULL)
        memset(p, 0, total);
    return p;
}

void *realloc(void *p, size_t n) {
    if (p == NULL)
        return malloc(n);
    struct block *b = (struct block *)((char *)p - HEADER);
    size_t old = b->size - HEADER;
    if (n <= old)
        return p;
    void *q = malloc(n);
    if (q == NULL)
        return NULL;
    memcpy(q, p, old);
    free(p);
    return q;
}

/* What exit calls, the last one first; C11 §7.22.4.2 asks for 32. */
static void (*at_exit[32])(void);
static int at_exit_count;

int atexit(void (*f)(void)) {
    if (at_exit_count == 32)
        return -1;
    at_exit[at_exit_count] = f;
    at_exit_count++;
    return 0;
}

_Noreturn void exit(int status) {
    while (at_exit_count > 0) {
        at_exit_count--;
        at_exit[at_exit_count]();
    }
    fflush(stdout);
    fflush(stderr);
    _exit(status);
}

_Noreturn void abort(void) {
    fflush(stdout);
    sigset_t set;
    sigemptyset(&set);
    sigaddset(&set, SIGABRT);
    sigprocmask(SIG_UNBLOCK, &set, NULL);
    raise(SIGABRT);
    /* It was ignored, or its handler returned. */
    signal(SIGABRT, SIG_DFL);
    raise(SIGABRT);
    _exit(134);
}

long atol(const char *s) {
    while (isspace((unsigned char)*s))
        s++;
    int neg = 0;
    if (*s == '-' || *s == '+') {
        neg = *s == '-';
        s++;
    }
    long v = 0;
    while (isdigit((unsigned char)*s)) {
        v = v * 10 + (*s - '0');
        s++;
    }
    return neg ? -v : v;
}

int atoi(const char *s) {
    return (int)atol(s);
}
