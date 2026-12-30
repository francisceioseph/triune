/* threads.c: <threads.h>, over <pthread.h>. */
#include <errno.h>
#include <stdlib.h>
#include <threads.h>

static int answer(int e) {
    return e == 0 ? thrd_success : e == EBUSY ? thrd_busy : e == ETIMEDOUT ? thrd_timedout
         : e == ENOMEM || e == EAGAIN ? thrd_nomem : thrd_error;
}

struct start {
    thrd_start_t f;
    void *arg;
};

/* The result of a thread is an int here, and a pointer there. */
static void *run(void *p) {
    struct start s = *(struct start *)p;
    free(p);
    return (void *)(long)s.f(s.arg);
}

int thrd_create(thrd_t *t, thrd_start_t start, void *arg) {
    struct start *s = malloc(sizeof *s);
    if (s == NULL)
        return thrd_nomem;
    s->f = start;
    s->arg = arg;
    int e = pthread_create(t, NULL, run, s);
    if (e != 0)
        free(s);
    return answer(e);
}

thrd_t thrd_current(void) {
    return pthread_self();
}

int thrd_equal(thrd_t a, thrd_t b) {
    return pthread_equal(a, b);
}

int thrd_sleep(const struct timespec *time, struct timespec *left) {
    return nanosleep(time, left) == 0 ? 0 : errno == EINTR ? -1 : -2;
}

void thrd_yield(void) {
    sched_yield();
}

_Noreturn void thrd_exit(int result) {
    pthread_exit((void *)(long)result);
}

int thrd_detach(thrd_t t) {
    return answer(pthread_detach(t));
}

int thrd_join(thrd_t t, int *result) {
    void *r;
    int e = pthread_join(t, &r);
    if (e == 0 && result != NULL)
        *result = (int)(long)r;
    return answer(e);
}

int mtx_init(mtx_t *m, int kind) {
    pthread_mutexattr_t a;
    pthread_mutexattr_init(&a);
    if (kind & mtx_recursive)
        pthread_mutexattr_settype(&a, PTHREAD_MUTEX_RECURSIVE);
    return answer(pthread_mutex_init(m, &a));
}

void mtx_destroy(mtx_t *m) {
    pthread_mutex_destroy(m);
}

int mtx_lock(mtx_t *m) {
    return answer(pthread_mutex_lock(m));
}

int mtx_trylock(mtx_t *m) {
    return answer(pthread_mutex_trylock(m));
}

int mtx_timedlock(mtx_t *m, const struct timespec *deadline) {
    return answer(pthread_mutex_timedlock(m, deadline));
}

int mtx_unlock(mtx_t *m) {
    return answer(pthread_mutex_unlock(m));
}

int cnd_init(cnd_t *c) {
    return answer(pthread_cond_init(c, NULL));
}

void cnd_destroy(cnd_t *c) {
    pthread_cond_destroy(c);
}

int cnd_signal(cnd_t *c) {
    return answer(pthread_cond_signal(c));
}

int cnd_broadcast(cnd_t *c) {
    return answer(pthread_cond_broadcast(c));
}

int cnd_wait(cnd_t *c, mtx_t *m) {
    return answer(pthread_cond_wait(c, m));
}

int cnd_timedwait(cnd_t *c, mtx_t *m, const struct timespec *deadline) {
    return answer(pthread_cond_timedwait(c, m, deadline));
}

int tss_create(tss_t *key, tss_dtor_t destroy) {
    return pthread_key_create(key, destroy) == 0 ? thrd_success : thrd_error;
}

void tss_delete(tss_t key) {
    pthread_key_delete(key);
}

void *tss_get(tss_t key) {
    return pthread_getspecific(key);
}

int tss_set(tss_t key, void *value) {
    return answer(pthread_setspecific(key, value));
}

void call_once(once_flag *once, void (*f)(void)) {
    pthread_once(once, f);
}
