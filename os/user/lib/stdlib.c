/* stdlib.c: memory allocation, exit and conversions.

   Blocks are multiples of 24 octets, a header of 24 included, so that a
   block can hold a __tword (3) and a long (8) at any multiple of 24. A
   freed block of up to SMALL octets goes to the list of its size, from
   which malloc takes it again; larger ones go to one list, by address,
   searched first fit. New blocks are cut from the top of the heap, which
   sbrk grows. Small blocks are never merged: the lists by size keep
   programs that make and free many small objects from cutting the heap into
   ever smaller pieces. A larger one is merged with those beside it, and
   goes back to the top if it is there: else a program that reads one file
   after another would grow with each.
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
#include "thread.h"

struct block {
    unsigned long size;           /* octets, the header included */
    struct block *next;
    unsigned long start;          /* of the block that this one is inside, or 0 */
};

#define HEADER 24
#define GROW 4392                 /* a multiple of 24, about two pages */
#define SMALL 1536                /* the largest size kept by size */

static struct block *bins[SMALL / 24 + 1];
static struct block *free_list;   /* the larger free blocks, by address */
static char *top;                 /* the unused space at the heap's end */
static char *top_end;

/* Puts block b, of b->size octets, on its list. */
static void put(struct block *b) {
    word size = (word)b->size;
    if (size <= SMALL) {
        b->next = bins[size / 24];
        bins[size / 24] = b;
        return;
    }
    struct block **link = &free_list;
    struct block *before = NULL;
    while (*link != NULL && (word)*link < (word)b) {
        before = *link;
        link = &before->next;
    }
    struct block *after = *link;
    if (after != NULL && (char *)b + size == (char *)after) {
        size += (word)after->size;
        after = after->next;
    }
    b->size = (unsigned long)size;
    b->next = after;
    if (before != NULL && (char *)before + (word)before->size == (char *)b) {
        before->size += b->size;
        before->next = after;
        b = before;
    } else {
        *link = b;
    }
    /* Only the last one can end where the top starts. */
    if (after == NULL && (char *)b + (word)b->size == top) {
        top = (char *)b;
        link = &free_list;
        while (*link != b)
            link = &(*link)->next;
        *link = NULL;
    }
}

/* A block of size octets cut from the top of the heap, which grows if it
   must; NULL when memory runs out. */
static struct block *cut(word size) {
    word left = (word)(top_end - top);
    if (left < size) {
        char *end = sbrk(0);
        if (end != top_end || top == NULL) {
            /* The first time, or somebody else moved the end of the heap. */
            char *rest = top;
            /* The heap starts where bss ends: align it to 24 (spec §11.6). */
            word misfit = (word)end % 24;
            if (misfit != 0 && sbrk((long)(24 - misfit)) == (char *)-1)
                return NULL;
            top = top_end = sbrk(0);
            if (left >= 48) {
                ((struct block *)rest)->size = (unsigned long)left;
                put((struct block *)rest);
            }
            left = 0;
        }
        word grow = size - left < GROW ? GROW : size - left;
        if (sbrk((long)grow) == (char *)-1)
            return NULL;
        top_end += grow;
    }
    struct block *b = (struct block *)top;
    b->size = (unsigned long)size;
    top = top + size;
    return b;
}

static void *take(size_t n) {
    if (n == 0)
        n = 1;
    word size = ((word)n + 23) / 24 * 24 + HEADER;
    if (size <= SMALL && bins[size / 24] != NULL) {
        struct block *b = bins[size / 24];
        bins[size / 24] = b->next;
        b->start = 0;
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
                b->start = 0;
                return (char *)b + HEADER;
            }
            link = &b->next;
        }
    }
    struct block *b = cut(size);
    if (b == NULL)
        return NULL;
    b->start = 0;
    return (char *)b + HEADER;
}

word __heap_lock;

void *malloc(size_t n) {
    if (!__threaded)
        return take(n);
    __lock(&__heap_lock);
    void *p = take(n);
    __unlock(&__heap_lock);
    return p;
}

void free(void *p) {
    if (p == NULL)
        return;
    struct block *b = (struct block *)((char *)p - HEADER);
    if (b->start != 0)
        b = (struct block *)(word)b->start;
    HOLD(__heap_lock);
    put(b);
    RELEASE(__heap_lock);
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

void *reallocarray(void *p, size_t n, size_t size) {
    if (size != 0 && (word)n > (word)SIZE_MAX / (word)size) {
        errno = ENOMEM;
        return NULL;
    }
    return realloc(p, n * size);
}

/* A block at a multiple of alignment, and of 24 as every block: inside a larger one,
   which free finds by the start in its header. */
void *aligned_alloc(size_t alignment, size_t n) {
    if (alignment == 0 || (alignment & (alignment - 1)) != 0) {
        errno = EINVAL;
        return NULL;
    }
    if (alignment <= 8)
        return malloc(n);
    word step = 3 * (word)alignment;
    if ((word)n > (word)SIZE_MAX - step - 2 * HEADER) {
        errno = ENOMEM;
        return NULL;
    }
    char *p = malloc(n + (size_t)step + HEADER);
    if (p == NULL)
        return NULL;
    word at = ((word)p + HEADER + step - 1) / step * step;
    struct block *whole = (struct block *)(p - HEADER);
    struct block *b = (struct block *)(at - HEADER);
    b->size = (unsigned long)((word)whole + (word)whole->size - (at - HEADER));
    b->start = (unsigned long)(word)whole;
    return (void *)at;
}

int posix_memalign(void **p, size_t alignment, size_t n) {
    int before = errno;
    if (alignment % sizeof(void *) != 0)
        return EINVAL;
    void *q = aligned_alloc(alignment, n);
    int e = q == NULL ? errno : 0;
    errno = before;
    if (e == 0)
        *p = q;
    return e;
}

/* What exit calls, the last one first; C11 §7.22.4.2 asks for 32. */
static void (*at_exit[32])(void);
static int at_exit_count;

static word at_exit_lock;

int atexit(void (*f)(void)) {
    HOLD(at_exit_lock);
    int i = at_exit_count;
    if (i < 32) {
        at_exit[i] = f;
        at_exit_count++;
    }
    RELEASE(at_exit_lock);
    return i < 32 ? 0 : -1;
}

_Noreturn void exit(int status) {
    while (at_exit_count > 0) {
        at_exit_count--;
        at_exit[at_exit_count]();
    }
    fflush(NULL);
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

/* What assert calls (C11 §7.2.1.1). */
_Noreturn void __assert_failed(const char *what, const char *file, int line, const char *function) {
    fprintf(stderr, "%s:%d: %s: Assertion `%s' failed.\n", file, line, function, what);
    abort();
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

/* What quick_exit calls, which leaves streams as they are. */
static void (*at_quick[32])(void);
static int at_quick_count;

int at_quick_exit(void (*f)(void)) {
    HOLD(at_exit_lock);
    int i = at_quick_count;
    if (i < 32) {
        at_quick[i] = f;
        at_quick_count++;
    }
    RELEASE(at_exit_lock);
    return i < 32 ? 0 : -1;
}

_Noreturn void quick_exit(int status) {
    while (at_quick_count > 0) {
        at_quick_count--;
        at_quick[at_quick_count]();
    }
    _exit(status);
}

_Noreturn void _Exit(int status) {
    _exit(status);
}

/* Numbers in base 64, the least digit first. */
static const char base64[] = "./0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

long a64l(const char *s) {
    unsigned v = 0;
    for (int i = 0; i < 6 && s[i] != 0; i++) {
        const char *at = strchr(base64, s[i]);
        if (at == NULL)
            break;
        v |= (unsigned)(at - base64) << (6 * i);
    }
    return (int)v;
}

char *l64a(long n) {
    static char text[7];
    unsigned v = (unsigned)n;
    int i = 0;
    for (; v != 0; v >>= 6)
        text[i++] = base64[v & 63];
    text[i] = 0;
    return text;
}

/* The next of the options at *s, which commas part: its place in names, or -1. */
int getsubopt(char **s, char *const *names, char **value) {
    char *option = *s;
    char *end = option + strcspn(option, ",");
    *s = *end == 0 ? end : end + 1;
    *end = 0;
    char *is = strchr(option, '=');
    size_t n = is == NULL ? strlen(option) : (size_t)(is - option);
    *value = is == NULL ? NULL : is + 1;
    for (int i = 0; names[i] != NULL; i++) {
        if (strlen(names[i]) == n && memcmp(names[i], option, n) == 0)
            return i;
    }
    *value = option;
    return -1;
}
