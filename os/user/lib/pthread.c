/* pthread.c: <pthread.h> (ADR-0114). */
#include <errno.h>
#include <signal.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include "thread.h"

#define PAGE 2187
#define STACK (27 * PAGE)         /* 59 049 trytes, if nobody says otherwise */

word __syscall(word n, word a, word b, word c, word d, word e);
word __new_thread(char *stack, word *tid, struct __thread *t, word *clear);

struct __thread __first;          /* the record of the first thread */
int __threaded;

static word threads;              /* the lock of what follows, and of each state */
static word living = 1;
static struct __thread *gone;     /* detached ones that ended: their memory is free
                                     once their tid is 0 */

word __tid(void) {
    struct __thread *t = __self();
    if (t->tid == 0)
        t->tid = __syscall(178, 0, 0, 0, 0, 0);
    return t->tid;
}

pthread_t pthread_self(void) {
    return __self();
}

int pthread_equal(pthread_t a, pthread_t b) {
    return a == b;
}

/* Gives back the memory of the detached threads that have ended. With the lock. */
static void clear_away(void) {
    struct __thread **link = &gone;
    while (*link != NULL) {
        struct __thread *t = *link;
        if (t->tid != 0) {
            link = &t->next;
            continue;
        }
        *link = t->next;
        if (t->map != NULL)
            munmap(t->map, (size_t)t->size);
    }
}

/* Where a new thread starts, called by __new_thread. */
_Noreturn void __thread_main(void) {
    struct __thread *t = __self();
    pthread_exit(t->start(t->arg));
}

int pthread_create(pthread_t *out, const pthread_attr_t *attr, void *(*start)(void *), void *arg) {
    int before = errno;
    word stack = attr == NULL || attr->stack == 0 ? STACK : (word)attr->stack;
    /* A page below the stack that nobody may use: one that grows too far faults. */
    word guard = attr == NULL ? PAGE : ((word)attr->guard + PAGE - 1) / PAGE * PAGE;
    word size = guard + (stack + (word)sizeof(struct __thread) + 24 + PAGE - 1) / PAGE * PAGE;
    if (!__threaded) {
        /* The first one can be waited for from now on, as the others. */
        struct __thread *me = __self();
        me->tid = __syscall(96, (word)&me->tid, 0, 0, 0, 0);
        __stdio_ready();
        __threaded = 1;
        me->many = 1;
    }
    __lock(&threads);
    clear_away();
    __unlock(&threads);
    /* On the stack of the program nothing is mapped, and later nothing given back. */
    char *given = attr == NULL ? NULL : attr->place;
    if (given != NULL)
        size = stack;
    char *map = given != NULL ? given : mmap(NULL, (size_t)size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (map == MAP_FAILED) {
        errno = before;
        return EAGAIN;
    }
    word e = given == NULL && guard > 0 && mprotect(map, (size_t)guard, PROT_NONE) < 0 ? -EAGAIN : 0;
    word at = ((word)map + size - (word)sizeof(struct __thread)) / 24 * 24;
    struct __thread *t = (struct __thread *)at;
    if (e == 0) {
        memset(t, 0, sizeof *t);
        t->state = attr != NULL && attr->detached ? DETACHED : JOINABLE;
        t->many = 1;
        t->start = start;
        t->arg = arg;
        t->map = map;
        t->size = given != NULL ? 0 : size;
        __add(&living, 1);
        /* It may run, and end, before the next line. */
        *out = t;
        e = __new_thread((char *)t, &t->tid, t, &t->tid);
        if (e < 0)
            __add(&living, -1);
    }
    if (e < 0 && given == NULL)
        munmap(map, (size_t)size);
    errno = before;
    return e < 0 ? (int)-e : 0;
}

static struct {
    word used;
    void (*destroy)(void *);
} keys[PTHREAD_KEYS_MAX];
static word key_lock;

/* Calls the destructors of the values that the thread has. One may set others. */
static void destroy_values(struct __thread *t) {
    for (int round = 0; round < PTHREAD_DESTRUCTOR_ITERATIONS; round++) {
        int any = 0;
        for (int i = 0; i < PTHREAD_KEYS_MAX; i++) {
            void *value = t->values[i];
            if (value == NULL)
                continue;
            t->values[i] = NULL;
            if (keys[i].used && keys[i].destroy != NULL) {
                keys[i].destroy(value);
                any = 1;
            }
        }
        if (!any)
            return;
    }
}

_Noreturn void pthread_exit(void *result) {
    struct __thread *t = __self();
    while (t->cleanup != NULL) {
        struct __cleanup *c = t->cleanup;
        t->cleanup = c->next;
        c->f(c->arg);
    }
    destroy_values(t);
    if (__add(&living, -1) == 1)
        exit(0);
    /* No handler may run once the memory can go. */
    sigset_t all;
    sigfillset(&all);
    sigprocmask(SIG_BLOCK, &all, NULL);
    __lock(&threads);
    t->result = result;
    if (t->state == DETACHED) {
        t->next = gone;
        gone = t;
    } else {
        t->state = ENDED;
    }
    __unlock(&threads);
    for (;;)
        __syscall(93, 0, 0, 0, 0, 0);
}

int pthread_join(pthread_t t, void **result) {
    if (t == __self())
        return EDEADLK;
    __lock(&threads);
    word state = t->state;
    __unlock(&threads);
    if (state == DETACHED)
        return EINVAL;
    word tid;
    while ((tid = t->tid) != 0)
        __wait(&t->tid, tid, NULL, 0);
    if (result != NULL)
        *result = t->result;
    if (t->map != NULL)
        munmap(t->map, (size_t)t->size);
    return 0;
}

int pthread_detach(pthread_t t) {
    int e = 0;
    __lock(&threads);
    if (t->state == DETACHED) {
        e = EINVAL;
    } else if (t->state == ENDED) {
        t->state = DETACHED;
        t->next = gone;
        gone = t;
    } else {
        t->state = DETACHED;
    }
    __unlock(&threads);
    return e;
}

int pthread_kill(pthread_t t, int sig) {
    if (sig < 0 || sig >= NSIG)
        return EINVAL;
    word tid = t == __self() ? __tid() : t->tid;
    if (tid == 0)
        return 0;                 /* it has ended, but was not joined */
    return (int)-__syscall(131, getpid(), tid, sig, 0, 0);
}

int pthread_sigmask(int how, const sigset_t *set, sigset_t *old) {
    return (int)-__syscall(135, how, (word)set, (word)old, 8, 0);
}

int pthread_once(pthread_once_t *once, void (*f)(void)) {
    for (;;) {
        word was = __replace(once, 0, 1); /* 1 while f runs, 2 after it */
        if (was == 2)
            return 0;
        if (was == 0) {
            f();
            *once = 2;
            __wake(once, ALL);
            return 0;
        }
        __wait(once, 1, NULL, 0);
    }
}

/* fork: the child has only the thread that called it, so that no other may be in
   the middle of the heap. What another held of a stream is let go. */
#define FORKS 16
static struct {
    void (*prepare)(void), (*parent)(void), (*child)(void);
} at_fork[FORKS];
static int at_forks;

int pthread_atfork(void (*prepare)(void), void (*parent)(void), void (*child)(void)) {
    __lock(&threads);
    int i = at_forks;
    if (i < FORKS) {
        at_fork[i].prepare = prepare;
        at_fork[i].parent = parent;
        at_fork[i].child = child;
        at_forks++;
    }
    __unlock(&threads);
    return i < FORKS ? 0 : ENOMEM;
}

/* The new process, with nothing of pthread_atfork. */
pid_t _Fork(void) {
    word r = __syscall(220, SIGCHLD, 0, 0, 0, 0);
    if (r < 0) {
        errno = (int)-r;
        return -1;
    }
    if (r == 0) {
        __self()->tid = 0;
        if (__threaded)
            __stdio_child();
        living = 1;
        gone = NULL;
        key_lock = 0;
        __threaded = 0;
        __self()->many = 0;
    }
    return (pid_t)r;
}

pid_t fork(void) {
    for (int i = at_forks - 1; i >= 0; i--) {
        if (at_fork[i].prepare != NULL)
            at_fork[i].prepare();
    }
    HOLD(threads);
    HOLD(__heap_lock);
    word r = __syscall(220, SIGCHLD, 0, 0, 0, 0);
    if (r == 0) {
        __self()->tid = 0;
        if (__threaded)
            __stdio_child();
        living = 1;
        gone = NULL;              /* their stacks stay, unused */
        key_lock = 0;
    }
    RELEASE(__heap_lock);
    RELEASE(threads);
    if (r == 0) {
        __threaded = 0;
        __self()->many = 0;
    }
    for (int i = 0; i < at_forks; i++) {
        void (*f)(void) = r == 0 ? at_fork[i].child : at_fork[i].parent;
        if (f != NULL)
            f();
    }
    if (r < 0) {
        errno = (int)-r;
        return -1;
    }
    return (pid_t)r;
}

int pthread_attr_init(pthread_attr_t *a) {
    a->detached = PTHREAD_CREATE_JOINABLE;
    a->explicit = PTHREAD_INHERIT_SCHED;
    a->stack = STACK;
    a->guard = PAGE;
    a->place = NULL;
    return 0;
}

int pthread_attr_destroy(pthread_attr_t *a) {
    (void)a;
    return 0;
}

int pthread_attr_setdetachstate(pthread_attr_t *a, int detached) {
    if (detached != PTHREAD_CREATE_JOINABLE && detached != PTHREAD_CREATE_DETACHED)
        return EINVAL;
    a->detached = detached;
    return 0;
}

int pthread_attr_getdetachstate(const pthread_attr_t *a, int *detached) {
    *detached = a->detached;
    return 0;
}

int pthread_attr_setstacksize(pthread_attr_t *a, size_t size) {
    if (size < PTHREAD_STACK_MIN)
        return EINVAL;
    a->stack = size;
    return 0;
}

int pthread_attr_getstacksize(const pthread_attr_t *a, size_t *size) {
    *size = a->stack;
    return 0;
}

int pthread_attr_setstack(pthread_attr_t *a, void *stack, size_t size) {
    if (size < PTHREAD_STACK_MIN || (word)stack % 3 != 0)
        return EINVAL;
    a->place = stack;
    a->stack = size;
    return 0;
}

int pthread_attr_getstack(const pthread_attr_t *a, void **stack, size_t *size) {
    *stack = a->place;
    *size = a->stack;
    return 0;
}

int pthread_attr_setguardsize(pthread_attr_t *a, size_t size) {
    a->guard = size;
    return 0;
}

int pthread_attr_getguardsize(const pthread_attr_t *a, size_t *size) {
    *size = a->guard;
    return 0;
}

int pthread_key_create(pthread_key_t *key, void (*destroy)(void *)) {
    __lock(&key_lock);
    int i = 0;
    while (i < PTHREAD_KEYS_MAX && keys[i].used)
        i++;
    if (i < PTHREAD_KEYS_MAX) {
        keys[i].used = 1;
        keys[i].destroy = destroy;
        *key = (pthread_key_t)i;
    }
    __unlock(&key_lock);
    return i < PTHREAD_KEYS_MAX ? 0 : EAGAIN;
}

/* The program sees to it that no thread has a value left, which a key made later
   would find. */
int pthread_key_delete(pthread_key_t key) {
    if (key >= PTHREAD_KEYS_MAX || !keys[key].used)
        return EINVAL;
    keys[key].used = 0;
    return 0;
}

void *pthread_getspecific(pthread_key_t key) {
    return key < PTHREAD_KEYS_MAX ? __self()->values[key] : NULL;
}

int pthread_setspecific(pthread_key_t key, const void *value) {
    if (key >= PTHREAD_KEYS_MAX || !keys[key].used)
        return EINVAL;
    __self()->values[key] = (void *)value;
    return 0;
}

void __cleanup_push(struct __cleanup *c) {
    c->next = __self()->cleanup;
    __self()->cleanup = c;
}

void __cleanup_pop(struct __cleanup *c, int run) {
    __self()->cleanup = c->next;
    if (run)
        c->f(c->arg);
}
