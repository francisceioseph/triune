/* lock.c: what threads wait for each other with (ADR-0114): mutexes, conditions,
   locks for readers and writers, barriers and semaphores. Each is made of machine
   words, which LR.W and SC.W change; the kernel is called only to wait, and to wake
   one who waits. */
#include <errno.h>
#include <semaphore.h>
#include "thread.h"

word __syscall(word n, word a, word b, word c, word d, word e);

int __wait(word *at, word value, const struct timespec *deadline, int realtime) {
    word r = __syscall(98, (word)at, 9 + (realtime ? 256 : 0), value, (word)deadline, 0);
    return r < 0 && r != -EAGAIN ? (int)-r : 0;
}

void __wake(word *at, word n) {
    __syscall(98, (word)at, 1, n, 0, 0);
}

/* Takes the lock, or returns an error number once deadline has come. */
static int take(word *lock, const struct timespec *deadline, int realtime) {
    if (__replace(lock, 0, 1) == 0)
        return 0;
    /* It says from now on that somebody waits: maybe nobody does, once this one
       has it, and then the kernel is called once for nothing. */
    while (__swap(lock, -1) != 0) {
        int e = __wait(lock, -1, deadline, realtime);
        if (e == ETIMEDOUT || e == EINVAL)
            return e;
    }
    return 0;
}

void __lock(word *lock) {
    take(lock, NULL, 1);
}

void __unlock(word *lock) {
    if (__swap(lock, 0) < 0)
        __wake(lock, 1);
}

/* Mutexes. */

int pthread_mutexattr_init(pthread_mutexattr_t *a) {
    a->kind = PTHREAD_MUTEX_DEFAULT;
    a->shared = PTHREAD_PROCESS_PRIVATE;
    return 0;
}

int pthread_mutexattr_destroy(pthread_mutexattr_t *a) {
    (void)a;
    return 0;
}

int pthread_mutexattr_settype(pthread_mutexattr_t *a, int kind) {
    if (kind < PTHREAD_MUTEX_NORMAL || kind > PTHREAD_MUTEX_ERRORCHECK)
        return EINVAL;
    a->kind = kind;
    return 0;
}

int pthread_mutexattr_gettype(const pthread_mutexattr_t *a, int *kind) {
    *kind = a->kind;
    return 0;
}

/* The kernel knows a word by where it is in memory, whoever looks at it: whatever
   processes share works for all of them. */
static int shared(int how) {
    return how == PTHREAD_PROCESS_PRIVATE || how == PTHREAD_PROCESS_SHARED ? 0 : EINVAL;
}

static int set_shared(int *to, int how) {
    int e = shared(how);
    if (e == 0)
        *to = how;
    return e;
}

int pthread_mutexattr_setpshared(pthread_mutexattr_t *a, int how) {
    return set_shared(&a->shared, how);
}

int pthread_mutexattr_getpshared(const pthread_mutexattr_t *a, int *how) {
    *how = a->shared;
    return 0;
}

/* Threads have one priority, so a mutex can lend none; and one whose owner ended stays
   locked. */
int pthread_mutexattr_setprotocol(pthread_mutexattr_t *a, int protocol) {
    (void)a;
    return protocol == PTHREAD_PRIO_NONE ? 0
           : protocol == PTHREAD_PRIO_INHERIT || protocol == PTHREAD_PRIO_PROTECT ? ENOTSUP : EINVAL;
}

int pthread_mutexattr_getprotocol(const pthread_mutexattr_t *a, int *protocol) {
    (void)a;
    *protocol = PTHREAD_PRIO_NONE;
    return 0;
}

int pthread_mutexattr_setrobust(pthread_mutexattr_t *a, int robust) {
    (void)a;
    return robust == PTHREAD_MUTEX_STALLED ? 0 : robust == PTHREAD_MUTEX_ROBUST ? ENOTSUP : EINVAL;
}

int pthread_mutexattr_getrobust(const pthread_mutexattr_t *a, int *robust) {
    (void)a;
    *robust = PTHREAD_MUTEX_STALLED;
    return 0;
}

int pthread_mutex_init(pthread_mutex_t *m, const pthread_mutexattr_t *a) {
    m->lock = 0;
    m->owner = 0;
    m->count = 0;
    m->kind = a == NULL ? PTHREAD_MUTEX_DEFAULT : a->kind;
    return 0;
}

int pthread_mutex_destroy(pthread_mutex_t *m) {
    return m->lock != 0 ? EBUSY : 0;
}

/* Whether the calling thread has m, which must know its owner. */
static int mine(pthread_mutex_t *m) {
    return m->kind != PTHREAD_MUTEX_NORMAL && m->owner == __tid();
}

/* One more time for a thread that has m. */
static int again(pthread_mutex_t *m, int e) {
    if (m->kind != PTHREAD_MUTEX_RECURSIVE)
        return e;
    m->count = m->count + 1;
    return 0;
}

static void got(pthread_mutex_t *m) {
    if (m->kind != PTHREAD_MUTEX_NORMAL) {
        m->owner = __tid();
        m->count = 1;
    }
}

/* Whether there are deadlines by this clock. */
static int known(clockid_t clock) {
    return clock == CLOCK_REALTIME || clock == CLOCK_MONOTONIC;
}

int pthread_mutex_clocklock(pthread_mutex_t *m, clockid_t clock, const struct timespec *deadline) {
    if (!known(clock))
        return EINVAL;
    if (mine(m))
        return again(m, EDEADLK);
    int e = take(&m->lock, deadline, clock == CLOCK_REALTIME);
    if (e == 0)
        got(m);
    return e;
}

int pthread_mutex_timedlock(pthread_mutex_t *m, const struct timespec *deadline) {
    return pthread_mutex_clocklock(m, CLOCK_REALTIME, deadline);
}

int pthread_mutex_lock(pthread_mutex_t *m) {
    return pthread_mutex_timedlock(m, NULL);
}

int pthread_mutex_trylock(pthread_mutex_t *m) {
    if (mine(m))
        return again(m, EBUSY);
    if (__replace(&m->lock, 0, 1) != 0)
        return EBUSY;
    got(m);
    return 0;
}

int pthread_mutex_unlock(pthread_mutex_t *m) {
    if (m->kind != PTHREAD_MUTEX_NORMAL) {
        if (!mine(m))
            return EPERM;
        m->count = m->count - 1;
        if (m->count > 0)
            return 0;
        m->owner = 0;
    }
    __unlock(&m->lock);
    return 0;
}

/* Conditions. Who waits remembers the turn, which each signal changes, before it
   lets the mutex go: so a signal that comes before it sleeps is not lost. */

int pthread_condattr_init(pthread_condattr_t *a) {
    a->clock = CLOCK_REALTIME;
    a->shared = PTHREAD_PROCESS_PRIVATE;
    return 0;
}

int pthread_condattr_destroy(pthread_condattr_t *a) {
    (void)a;
    return 0;
}

int pthread_condattr_setclock(pthread_condattr_t *a, clockid_t clock) {
    if (clock != CLOCK_REALTIME && clock != CLOCK_MONOTONIC)
        return EINVAL;
    a->clock = clock;
    return 0;
}

int pthread_condattr_getclock(const pthread_condattr_t *a, clockid_t *clock) {
    *clock = a->clock;
    return 0;
}

int pthread_condattr_setpshared(pthread_condattr_t *a, int how) {
    return set_shared(&a->shared, how);
}

int pthread_condattr_getpshared(const pthread_condattr_t *a, int *how) {
    *how = a->shared;
    return 0;
}

int pthread_cond_init(pthread_cond_t *c, const pthread_condattr_t *a) {
    c->turn = 0;
    c->waiting = 0;
    c->clock = a == NULL ? CLOCK_REALTIME : a->clock;
    return 0;
}

int pthread_cond_destroy(pthread_cond_t *c) {
    return c->waiting != 0 ? EBUSY : 0;
}

int pthread_cond_clockwait(pthread_cond_t *c, pthread_mutex_t *m, clockid_t clock,
                           const struct timespec *deadline) {
    if (!known(clock))
        return EINVAL;
    if (m->kind != PTHREAD_MUTEX_NORMAL && !mine(m))
        return EPERM;
    word turn = c->turn;
    word count = m->count;
    __add(&c->waiting, 1);
    m->count = 1;
    pthread_mutex_unlock(m);
    int e = __wait(&c->turn, turn, deadline, clock == CLOCK_REALTIME);
    __add(&c->waiting, -1);
    pthread_mutex_lock(m);
    m->count = count;
    return e == EINTR ? 0 : e;
}

int pthread_cond_timedwait(pthread_cond_t *c, pthread_mutex_t *m,
                           const struct timespec *deadline) {
    return pthread_cond_clockwait(c, m, c->clock, deadline);
}

int pthread_cond_wait(pthread_cond_t *c, pthread_mutex_t *m) {
    return pthread_cond_timedwait(c, m, NULL);
}

static int next_turn(pthread_cond_t *c, word n) {
    if (c->waiting != 0) {
        __add(&c->turn, 1);
        __wake(&c->turn, n);
    }
    return 0;
}

int pthread_cond_signal(pthread_cond_t *c) {
    return next_turn(c, 1);
}

int pthread_cond_broadcast(pthread_cond_t *c) {
    return next_turn(c, ALL);
}

/* Readers and writers. readers is how many read, or −1 while one writes. A writer
   that waits goes before readers that come later, else it might wait for ever. */

int pthread_rwlockattr_init(pthread_rwlockattr_t *a) {
    a->shared = PTHREAD_PROCESS_PRIVATE;
    return 0;
}

int pthread_rwlockattr_destroy(pthread_rwlockattr_t *a) {
    (void)a;
    return 0;
}

int pthread_rwlockattr_setpshared(pthread_rwlockattr_t *a, int how) {
    return set_shared(&a->shared, how);
}

int pthread_rwlockattr_getpshared(const pthread_rwlockattr_t *a, int *how) {
    *how = a->shared;
    return 0;
}

int pthread_rwlock_init(pthread_rwlock_t *l, const pthread_rwlockattr_t *a) {
    (void)a;
    l->lock = 0;
    l->turn = 0;
    l->readers = 0;
    l->writers = 0;
    l->waiting = 0;
    return 0;
}

int pthread_rwlock_destroy(pthread_rwlock_t *l) {
    return l->readers != 0 ? EBUSY : 0;
}

static int enter(pthread_rwlock_t *l, int write, int now, clockid_t clock,
                 const struct timespec *deadline) {
    int e = 0;
    __lock(&l->lock);
    l->writers = l->writers + write;
    while (write ? l->readers != 0 : l->readers < 0 || l->writers > 0) {
        if (now)
            e = EBUSY;
        if (e != 0)
            break;
        word turn = l->turn;
        l->waiting = l->waiting + 1;
        __unlock(&l->lock);
        e = __wait(&l->turn, turn, deadline, clock == CLOCK_REALTIME);
        if (e == EINTR)
            e = 0;
        __lock(&l->lock);
        l->waiting = l->waiting - 1;
    }
    l->writers = l->writers - write;
    if (e == 0)
        l->readers = write ? -1 : l->readers + 1;
    /* Readers may have waited for this writer, which gives up. */
    int wake = e != 0 && write && l->waiting > 0;
    if (wake)
        l->turn = l->turn + 1;
    __unlock(&l->lock);
    if (wake)
        __wake(&l->turn, ALL);
    return e;
}

int pthread_rwlock_rdlock(pthread_rwlock_t *l) {
    return enter(l, 0, 0, CLOCK_REALTIME, NULL);
}

int pthread_rwlock_tryrdlock(pthread_rwlock_t *l) {
    return enter(l, 0, 1, CLOCK_REALTIME, NULL);
}

int pthread_rwlock_timedrdlock(pthread_rwlock_t *l, const struct timespec *deadline) {
    return enter(l, 0, 0, CLOCK_REALTIME, deadline);
}

int pthread_rwlock_wrlock(pthread_rwlock_t *l) {
    return enter(l, 1, 0, CLOCK_REALTIME, NULL);
}

int pthread_rwlock_trywrlock(pthread_rwlock_t *l) {
    return enter(l, 1, 1, CLOCK_REALTIME, NULL);
}

int pthread_rwlock_timedwrlock(pthread_rwlock_t *l, const struct timespec *deadline) {
    return enter(l, 1, 0, CLOCK_REALTIME, deadline);
}

int pthread_rwlock_clockrdlock(pthread_rwlock_t *l, clockid_t clock,
                               const struct timespec *deadline) {
    return known(clock) ? enter(l, 0, 0, clock, deadline) : EINVAL;
}

int pthread_rwlock_clockwrlock(pthread_rwlock_t *l, clockid_t clock,
                               const struct timespec *deadline) {
    return known(clock) ? enter(l, 1, 0, clock, deadline) : EINVAL;
}

int pthread_rwlock_unlock(pthread_rwlock_t *l) {
    __lock(&l->lock);
    l->readers = l->readers < 0 ? 0 : l->readers - 1;
    int wake = l->readers == 0 && l->waiting > 0;
    if (wake)
        l->turn = l->turn + 1;
    __unlock(&l->lock);
    if (wake)
        __wake(&l->turn, ALL);
    return 0;
}

/* Barriers. */

int pthread_barrierattr_init(pthread_barrierattr_t *a) {
    a->shared = PTHREAD_PROCESS_PRIVATE;
    return 0;
}

int pthread_barrierattr_destroy(pthread_barrierattr_t *a) {
    (void)a;
    return 0;
}

int pthread_barrierattr_setpshared(pthread_barrierattr_t *a, int how) {
    return set_shared(&a->shared, how);
}

int pthread_barrierattr_getpshared(const pthread_barrierattr_t *a, int *how) {
    *how = a->shared;
    return 0;
}

int pthread_barrier_init(pthread_barrier_t *b, const pthread_barrierattr_t *a, unsigned int n) {
    (void)a;
    if (n == 0)
        return EINVAL;
    b->lock = 0;
    b->turn = 0;
    b->need = (word)n;
    b->here = 0;
    return 0;
}

int pthread_barrier_destroy(pthread_barrier_t *b) {
    return b->here != 0 ? EBUSY : 0;
}

int pthread_barrier_wait(pthread_barrier_t *b) {
    __lock(&b->lock);
    word turn = b->turn;
    b->here = b->here + 1;
    if (b->here == b->need) {
        b->here = 0;
        b->turn = turn + 1;
        __unlock(&b->lock);
        __wake(&b->turn, ALL);
        return PTHREAD_BARRIER_SERIAL_THREAD;
    }
    __unlock(&b->lock);
    while (b->turn == turn)
        __wait(&b->turn, turn, NULL, 0);
    return 0;
}

/* Locks that do not sleep, but let others run. */

int pthread_spin_init(pthread_spinlock_t *l, int how) {
    l->lock = 0;
    return shared(how);
}

int pthread_spin_destroy(pthread_spinlock_t *l) {
    (void)l;
    return 0;
}

int pthread_spin_trylock(pthread_spinlock_t *l) {
    return __replace(&l->lock, 0, 1) == 0 ? 0 : EBUSY;
}

int pthread_spin_lock(pthread_spinlock_t *l) {
    for (int tries = 1; pthread_spin_trylock(l) != 0; tries++) {
        if (tries % 81 == 0)
            sched_yield();
    }
    return 0;
}

int pthread_spin_unlock(pthread_spinlock_t *l) {
    __swap(&l->lock, 0);
    return 0;
}

/* Semaphores. */

static int fail(int e) {
    errno = e;
    return -1;
}

int sem_init(sem_t *s, int how, unsigned int value) {
    (void)how;
    if (value > SEM_VALUE_MAX)
        return fail(EINVAL);
    s->value = (word)value;
    s->waiting = 0;
    return 0;
}

int sem_destroy(sem_t *s) {
    return s->waiting != 0 ? fail(EBUSY) : 0;
}

int sem_trywait(sem_t *s) {
    for (;;) {
        word value = s->value;
        if (value == 0)
            return fail(EAGAIN);
        if (__replace(&s->value, value, value - 1) == value)
            return 0;
    }
}

int sem_clockwait(sem_t *s, clockid_t clock, const struct timespec *deadline) {
    if (!known(clock))
        return fail(EINVAL);
    int before = errno;
    while (sem_trywait(s) < 0) {
        __add(&s->waiting, 1);
        int e = __wait(&s->value, 0, deadline, clock == CLOCK_REALTIME);
        __add(&s->waiting, -1);
        if (e != 0)
            return fail(e);
    }
    errno = before;
    return 0;
}

int sem_timedwait(sem_t *s, const struct timespec *deadline) {
    return sem_clockwait(s, CLOCK_REALTIME, deadline);
}

int sem_wait(sem_t *s) {
    return sem_timedwait(s, NULL);
}

int sem_post(sem_t *s) {
    word value;
    do {
        value = s->value;
        if (value >= SEM_VALUE_MAX)
            return fail(EOVERFLOW);
    } while (__replace(&s->value, value, value + 1) != value);
    if (s->waiting != 0)
        __wake(&s->value, 1);
    return 0;
}

int sem_getvalue(sem_t *s, int *value) {
    *value = (int)s->value;
    return 0;
}
