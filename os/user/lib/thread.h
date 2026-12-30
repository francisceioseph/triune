/* thread.h: what the C library knows of threads (ADR-0114). tp holds the address
   of the record of the thread that runs. */
#ifndef _THREAD_H
#define _THREAD_H
#include <pthread.h>
#include <stdio.h>

typedef __tword word;

struct __thread {
    int err;                      /* errno: must come first, see __errno */
    word many;                    /* not 0 once there may be another thread */
    void *objects[3];             /* for the runtime of TObjC: struct TOThread */
    word tid;                     /* the kernel makes it 0 and wakes who waits when the
                                     thread has ended; 0 until asked if it is the only one */
    word state;                   /* of these: */
#define JOINABLE 0
#define DETACHED 1
#define ENDED 2                   /* joinable, and will not run any more */
    void *(*start)(void *);
    void *arg;
    void *result;
    struct __cleanup *cleanup;
    int flags;                    /* of <fenv.h> */
    void *locale;                 /* of uselocale, or NULL */
    struct __thread *next;        /* of the detached ones that have ended */
    char *map;                    /* its memory: a page to run into, the stack, this */
    word size;
    void *values[PTHREAD_KEYS_MAX];
};

struct __thread *__self(void);

/* Whether there ever was a second thread. Until then no lock is needed. */
extern int __threaded;

/* What one thread does to a word that others change too, as if at once. Each
   returns what the word was. */
word __swap(word *at, word value);
word __add(word *at, word n);
word __replace(word *at, word old, word value); /* only if it is old */

/* A lock is 0 if it is free, 1 if a thread has it, and −1 if besides others may
   wait for it: only then does letting it go call the kernel. */
void __lock(word *lock);
void __unlock(word *lock);

/* Waits while *at is value, until deadline if it is not NULL, by the clock of 1970
   if realtime. Returns 0 or an error number; it may also return for nothing. */
int __wait(word *at, word value, const struct timespec *deadline, int realtime);
#define ALL 6561                  /* more than there are threads */
void __wake(word *at, word n);
word __tid(void);

/* The library's own locks do nothing while there is one thread. */
#define HOLD(lock) do { if (__threaded) __lock(&lock); } while (0)
#define RELEASE(lock) do { if (__threaded) __unlock(&lock); } while (0)

extern word __heap_lock;
void __stdio_ready(void);         /* before the second thread starts */
void __stdio_child(void);         /* in the child of fork */
void __hold_file(FILE *f);
void __release_file(FILE *f);
#endif
