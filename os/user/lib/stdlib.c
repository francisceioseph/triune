/* stdlib.c: memory allocation, exit and conversions.

   malloc keeps a list of free blocks, each with a header of 24 octets, and
   grows the heap with sbrk. Blocks are multiples of 24, so that a block can
   hold a __tword (3) and a long (8) at any multiple of 24. */
#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

struct block {
    unsigned long size;           /* octets, the header included */
    struct block *next;
    unsigned long pad;
};

static struct block *free_list;

#define HEADER 24
#define GROW 4374

void *malloc(size_t n) {
    if (n == 0)
        n = 1;
    size_t size = (n + 23) / 24 * 24 + HEADER;
    struct block **link = &free_list;
    for (struct block *b = free_list; b != NULL; b = b->next) {
        if (b->size >= size) {
            if (b->size >= size + HEADER + 24) {
                struct block *rest = (struct block *)((char *)b + size);
                rest->size = b->size - size;
                rest->next = b->next;
                *link = rest;
                b->size = size;
            } else {
                *link = b->next;
            }
            return (char *)b + HEADER;
        }
        link = &b->next;
    }
    size_t grow = size < GROW ? GROW : size;
    /* The heap starts where bss ends: align it to 24 (spec §11.6). */
    long misfit = (long)sbrk(0) % 24;
    if (misfit != 0 && sbrk(24 - misfit) == (char *)-1)
        return NULL;
    char *p = sbrk((long)grow);
    if (p == (char *)-1)
        return NULL;
    struct block *b = (struct block *)p;
    b->size = size;
    if (grow >= size + HEADER + 24) {
        struct block *rest = (struct block *)(p + size);
        rest->size = grow - size;
        rest->next = free_list;
        free_list = rest;
    } else {
        b->size = grow;
    }
    return p + HEADER;
}

void free(void *p) {
    if (p == NULL)
        return;
    struct block *b = (struct block *)((char *)p - HEADER);
    b->next = free_list;
    free_list = b;
}

void *calloc(size_t n, size_t size) {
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

_Noreturn void exit(int status) {
    fflush(stdout);
    fflush(stderr);
    _exit(status);
}

_Noreturn void abort(void) {
    fflush(stdout);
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

char *getenv(const char *name) {
    (void)name;
    return NULL;
}
