/* tasks.c: tasks that end with the scope that began them, and actors
   (ADR-0115). */
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <tobjc.h>

void __lock(__tword *lock);
void __unlock(__tword *lock);

struct TOWork {
    id closure;
    void (*run)(id closure, void *result);
    struct TOWork *parent;        /* the task that waits for this one, or NULL */
    id error;                     /* what it threw */
    pthread_t thread;
    __tword cancelled;
    _Bool joined;                 /* it has ended, and its result is here */
    _Bool counted;                /* the result is an object */
    /* The result, at a multiple of 24, as every type wants (spec §11.6). */
    char *result;
};

/* Runs w in this thread. */
static void work(struct TOWork *w) {
    struct TOThread *me = TO_THREAD;
    struct TOWork *before = me->task;
    me->task = w;
    w->run(w->closure, w->result);
    w->error = to_caught();
    me->task = before;
}

static void *begin(void *w) {
    work((struct TOWork *)w);
    return NULL;
}

struct TOWork *to_start(id closure, void (*run)(id closure, void *result), size_t size, _Bool counted) {
    size_t head = (sizeof(struct TOWork) + 23) / 24 * 24;
    struct TOWork *w = malloc(head + size);
    if (w == NULL) {
        fflush(stdout);
        fprintf(stderr, "cannot start a task: out of memory\n");
        abort();
    }
    memset(w, 0, head + size);
    w->closure = closure;
    w->run = run;
    w->parent = TO_THREAD->task;
    w->counted = counted;
    w->result = (char *)w + head;
    if (pthread_create(&w->thread, NULL, begin, w) != 0) {
        work(w);
        w->joined = 1;
    }
    return w;
}

/* Waits for w, outside the actor whose method runs here: w may send it messages. */
static void join(struct TOWork *w) {
    if (w->joined)
        return;
    id actor = TO_THREAD->actor;
    if (actor != NULL)
        __unlock(&((struct TOActor *)actor)->lock);
    pthread_join(w->thread, NULL);
    if (actor != NULL)
        __lock(&((struct TOActor *)actor)->lock);
    w->joined = 1;
}

void *to_await(struct TOWork *w) {
    join(w);
    if (w->error != NULL)
        to_throw(to_retain(w->error));
    return w->result;
}

void to_cancel(struct TOWork *w) {
    w->cancelled = 1;
}

void to_end(struct TOWork *w) {
    if (!w->joined)
        to_cancel(w);
    join(w);
    if (w->counted)
        to_release(*(id *)w->result);
    to_release(w->error);
    to_release(w->closure);
    free(w);
}

/* Each task waits for those that it began, so the ones above are there. */
_Bool to_cancelled(void) {
    for (struct TOWork *w = TO_THREAD->task; w != NULL; w = w->parent)
        if (w->cancelled)
            return 1;
    return 0;
}

static void run_object(id closure, void *result) {
    *(id *)result = ((id (*)(id))((struct TOClosure *)closure)->fn)(closure);
}

struct TOWork *to_start_object(id closure) {
    return to_start(to_retain(closure), run_object, sizeof(id), 1);
}

id to_await_object(struct TOWork *w) {
    return to_retain(*(id *)to_await(w));
}

/* An actor's lock is taken even while there is one thread: a second may begin
   while a method runs. */
id to_enter(id actor) {
    struct TOThread *me = TO_THREAD;
    id before = me->actor;
    if (before == actor)
        return before;
    if (before != NULL)
        __unlock(&((struct TOActor *)before)->lock);
    __lock(&((struct TOActor *)actor)->lock);
    me->actor = actor;
    return before;
}

void to_leave(id actor, id before) {
    if (before == actor)
        return;
    __unlock(&((struct TOActor *)actor)->lock);
    TO_THREAD->actor = before;
    if (before != NULL)
        __lock(&((struct TOActor *)before)->lock);
}
