/* threads.c: <pthread.h> and <semaphore.h> on several harts (ADR-0114). */
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <pwd.h>
#include <semaphore.h>
#include <signal.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define MANY 8
#define ROUNDS 400

static void rest(long ms) {
    struct timespec t = {0, ms * 1000000};
    nanosleep(&t, NULL);
}

static struct timespec in_ms(clockid_t clock, long ms) {
    struct timespec t;
    clock_gettime(clock, &t);
    t.tv_nsec += ms * 1000000;
    t.tv_sec += t.tv_nsec / 1000000000;
    t.tv_nsec = t.tv_nsec % 1000000000;
    return t;
}

static void start(pthread_t *t, void *(*f)(void *), void *arg) {
    int e = pthread_create(t, NULL, f, arg);
    if (e != 0) {
        printf("pthread_create: %s\n", strerror(e));
        exit(1);
    }
}

/* ---- Locks ---- */

static pthread_mutex_t m = PTHREAD_MUTEX_INITIALIZER;
static int total;

static void *adds(void *arg) {
    for (int i = 0; i < ROUNDS; i++) {
        pthread_mutex_lock(&m);
        int now = total;
        if (i % 16 == 0)
            sched_yield();
        total = now + 1;
        pthread_mutex_unlock(&m);
    }
    return arg;
}

static void mutexes(void) {
    pthread_t t[MANY];
    int back = 0;
    for (int i = 0; i < MANY; i++)
        start(&t[i], adds, (void *)(__tword)i);
    for (int i = 0; i < MANY; i++) {
        void *r;
        pthread_join(t[i], &r);
        back += (int)(__tword)r;
    }
    printf("mutex: %d, results %d\n", total, back);

    pthread_mutexattr_t a;
    pthread_mutex_t k;
    pthread_mutexattr_init(&a);
    pthread_mutexattr_settype(&a, PTHREAD_MUTEX_RECURSIVE);
    pthread_mutex_init(&k, &a);
    int r1 = pthread_mutex_lock(&k), r2 = pthread_mutex_trylock(&k), r3 = pthread_mutex_lock(&k);
    int u1 = pthread_mutex_unlock(&k), u2 = pthread_mutex_unlock(&k), u3 = pthread_mutex_unlock(&k);
    printf("recursive: %d %d %d, %d %d %d, %s\n", r1, r2, r3, u1, u2, u3,
           strerror(pthread_mutex_unlock(&k)));
    pthread_mutexattr_settype(&a, PTHREAD_MUTEX_ERRORCHECK);
    pthread_mutex_init(&k, &a);
    pthread_mutex_lock(&k);
    printf("errorcheck: %s, %s\n", strerror(pthread_mutex_lock(&k)),
           strerror(pthread_mutex_trylock(&k)));
    struct timespec soon = in_ms(CLOCK_REALTIME, 20);
    pthread_mutex_lock(&m);
    printf("timedlock: %s\n", strerror(pthread_mutex_timedlock(&m, &soon)));
    pthread_mutex_unlock(&m);
}

/* ---- Conditions: a queue of 4 between makers and takers ---- */

static pthread_cond_t room = PTHREAD_COND_INITIALIZER, some = PTHREAD_COND_INITIALIZER;
static int queue[4], first, held, sum;

static void *makes(void *arg) {
    int from = (int)(__tword)arg;
    for (int i = from; i < from + 100; i++) {
        pthread_mutex_lock(&m);
        while (held == 4)
            pthread_cond_wait(&room, &m);
        queue[(first + held) % 4] = i;
        held++;
        pthread_cond_signal(&some);
        pthread_mutex_unlock(&m);
    }
    return NULL;
}

static void *takes(void *arg) {
    int *n = arg;
    for (;;) {
        pthread_mutex_lock(&m);
        while (held == 0)
            pthread_cond_wait(&some, &m);
        int v = queue[first];
        first = (first + 1) % 4;
        held--;
        if (v >= 0)
            sum += v;
        pthread_cond_signal(&room);
        pthread_mutex_unlock(&m);
        if (v < 0)
            return NULL;
        ++*n;
    }
}

static void conditions(void) {
    pthread_t maker[3], taker[3];
    int n[3] = {0, 0, 0};
    for (int i = 0; i < 3; i++) {
        start(&taker[i], takes, &n[i]);
        start(&maker[i], makes, (void *)(__tword)(i * 100));
    }
    for (int i = 0; i < 3; i++)
        pthread_join(maker[i], NULL);
    for (int i = 0; i < 3; i++) {
        pthread_mutex_lock(&m);
        while (held == 4)
            pthread_cond_wait(&room, &m);
        queue[(first + held) % 4] = -1;
        held++;
        pthread_cond_signal(&some);
        pthread_mutex_unlock(&m);
    }
    for (int i = 0; i < 3; i++)
        pthread_join(taker[i], NULL);
    printf("queue: %d taken, sum %d\n", n[0] + n[1] + n[2], sum);

    pthread_condattr_t a;
    pthread_cond_t c;
    pthread_condattr_init(&a);
    pthread_condattr_setclock(&a, CLOCK_MONOTONIC);
    pthread_cond_init(&c, &a);
    struct timespec soon = in_ms(CLOCK_MONOTONIC, 20);
    pthread_mutex_lock(&m);
    printf("timedwait: %s\n", strerror(pthread_cond_timedwait(&c, &m, &soon)));
    pthread_mutex_unlock(&m);
}

/* ---- Readers and writers, barriers, once, semaphores ---- */

static pthread_rwlock_t rw = PTHREAD_RWLOCK_INITIALIZER;
static int left_side, right_side, torn;

static void *reads(void *arg) {
    for (int i = 0; i < 200; i++) {
        pthread_rwlock_rdlock(&rw);
        int l = left_side;
        if (i % 20 == 0)
            sched_yield();
        if (l != right_side)
            torn++;
        pthread_rwlock_unlock(&rw);
    }
    return arg;
}

static void *writes(void *arg) {
    for (int i = 0; i < 100; i++) {
        pthread_rwlock_wrlock(&rw);
        left_side++;
        if (i % 10 == 0)
            sched_yield();
        right_side++;
        pthread_rwlock_unlock(&rw);
    }
    return arg;
}

static pthread_barrier_t gate;
static pthread_once_t once = PTHREAD_ONCE_INIT;
static __tword serial, early, arrived;
static int prepared;
static sem_t sem;

static void prepare(void) {
    rest(5);
    prepared++;
}

static void *meets(void *arg) {
    pthread_once(&once, prepare);
    if (prepared != 1)
        early++;
    for (int i = 0; i < 20; i++) {
        pthread_mutex_lock(&m);
        arrived++;
        pthread_mutex_unlock(&m);
        int last = pthread_barrier_wait(&gate) == PTHREAD_BARRIER_SERIAL_THREAD;
        pthread_mutex_lock(&m);
        if (arrived < 4 * (i + 1))
            early++;
        serial += last;
        pthread_mutex_unlock(&m);
        pthread_barrier_wait(&gate);
    }
    return arg;
}

static void *posts(void *arg) {
    for (int i = 0; i < 50; i++)
        sem_post(&sem);
    return arg;
}

static void others(void) {
    pthread_t t[4];
    for (int i = 0; i < 4; i++)
        start(&t[i], i < 2 ? reads : writes, NULL);
    for (int i = 0; i < 4; i++)
        pthread_join(t[i], NULL);
    int r = pthread_rwlock_tryrdlock(&rw), w = pthread_rwlock_trywrlock(&rw);
    pthread_rwlock_unlock(&rw);
    printf("rwlock: %d written, %d torn; %d, %s\n", right_side, torn, r, strerror(w));

    pthread_barrier_init(&gate, NULL, 4);
    for (int i = 0; i < 4; i++)
        start(&t[i], meets, NULL);
    for (int i = 0; i < 4; i++)
        pthread_join(t[i], NULL);
    printf("barrier: %d serial, %d early; once: %d\n", (int)serial, (int)early, prepared);

    sem_init(&sem, 0, 0);
    start(&t[0], posts, NULL);
    start(&t[1], posts, NULL);
    for (int i = 0; i < 100; i++)
        sem_wait(&sem);
    int left;
    sem_getvalue(&sem, &left);
    struct timespec soon = in_ms(CLOCK_REALTIME, 10);
    int s = sem_timedwait(&sem, &soon);
    printf("semaphore: %d left, %d %s\n", left, s, strerror(errno));
    pthread_join(t[0], NULL);
    pthread_join(t[1], NULL);

    /* One that two processes share. */
    sem_t *both = mmap(NULL, sizeof *both, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    sem_init(both, 1, 0);
    if (fork() == 0) {
        rest(10);
        sem_post(both);
        _exit(0);
    }
    sem_wait(both);
    wait(NULL);
    printf("semaphore of two processes: ok\n");
}

/* ---- What each thread has for itself ---- */

static pthread_key_t key;
static __tword destroyed;
static char order[40];

static void destroy(void *value) {
    __tword n = *(int *)value;
    free(value);
    pthread_mutex_lock(&m);
    destroyed += n;
    pthread_mutex_unlock(&m);
}

static void *own(void *arg) {
    int *v = malloc(sizeof *v);
    *v = (int)(__tword)arg;
    pthread_setspecific(key, v);
    errno = *v;
    for (int i = 0; i < 10; i++) {
        close(-1 - i);
        if (errno != EBADF)
            return "errno of another";
        errno = *v;
        sched_yield();
        if (errno != *v || pthread_getspecific(key) != v)
            return "value of another";
    }
    return "own";
}

static void note(void *s) {
    strcat(order, s);
}

static void deep(void) {
    pthread_cleanup_push(note, "a");
    pthread_cleanup_push(note, "b");
    pthread_cleanup_pop(1);
    pthread_cleanup_push(note, "c");
    pthread_exit("exited");
    pthread_cleanup_pop(0);
    pthread_cleanup_pop(0);
}

static void *leaves(void *arg) {
    (void)arg;
    deep();
    return "returned";
}

static void *naps(void *arg) {
    rest(1);
    sem_post(arg);
    return NULL;
}

static void of_its_own(void) {
    pthread_t t[4];
    void *r;
    int good = 0;
    pthread_key_create(&key, destroy);
    for (int i = 0; i < 4; i++)
        start(&t[i], own, (void *)(__tword)(i + 1));
    for (int i = 0; i < 4; i++) {
        pthread_join(t[i], &r);
        good += strcmp(r, "own") == 0;
    }
    printf("own: %d, destroyed %d\n", good, (int)destroyed);
    start(&t[0], leaves, NULL);
    pthread_join(t[0], &r);
    printf("exit: %s, cleanup %s\n", (char *)r, order);

    /* Many that nobody waits for: their memory comes back. */
    pthread_attr_t a;
    pthread_attr_init(&a);
    pthread_attr_setdetachstate(&a, PTHREAD_CREATE_DETACHED);
    pthread_attr_setstacksize(&a, PTHREAD_STACK_MIN);
    sem_init(&sem, 0, 0);
    int made = 0;
    for (int i = 0; i < 100; i++) {
        made += pthread_create(&t[0], &a, naps, &sem) == 0;
        sem_wait(&sem);
    }
    printf("detached: %d\n", made);
    /* As many as there can be. */
    pthread_attr_setdetachstate(&a, PTHREAD_CREATE_JOINABLE);
    static pthread_t lot[100];
    int n = 0, e = 0;
    pthread_mutex_lock(&m);
    while (n < 100 && (e = pthread_create(&lot[n], &a, adds, NULL)) == 0)
        n++;
    pthread_mutex_unlock(&m);
    for (int i = 0; i < n; i++)
        pthread_join(lot[i], NULL);
    printf("at once: %s, then %s\n", n >= 32 ? "32 or more" : "too few", strerror(e));
}

/* ---- malloc and streams ---- */

static void *allocates(void *arg) {
    unsigned char mark = (unsigned char)(__tword)arg;
    unsigned char *p[16];
    memset(p, 0, sizeof p);
    for (int i = 0; i < 300; i++) {
        int k = i * 7 % 16;
        int size = 20 + i * 37 % 900;
        if (p[k] != NULL) {
            if (p[k][0] != mark || p[k][19] != mark)
                return "bad";
            free(p[k]);
        }
        p[k] = malloc((size_t)size);
        memset(p[k], mark, (size_t)size);
    }
    for (int k = 0; k < 16; k++)
        free(p[k]);
    return "good";
}

static void *prints(void *arg) {
    for (int i = 0; i < 40; i++)
        fprintf(arg, "%s %d %s\n", "a line", 12345, "in one piece");
    return NULL;
}

static void library(void) {
    pthread_t t[4];
    int good = 0;
    for (int i = 0; i < 4; i++)
        start(&t[i], allocates, (void *)(__tword)(i + 1));
    for (int i = 0; i < 4; i++) {
        void *r;
        pthread_join(t[i], &r);
        good += strcmp(r, "good") == 0;
    }
    FILE *f = fopen("/lines", "w+");
    for (int i = 0; i < 4; i++)
        start(&t[i], prints, f);
    for (int i = 0; i < 4; i++)
        pthread_join(t[i], NULL);
    fclose(f);
    f = fopen("/lines", "r");
    char line[100];
    int whole = 0;
    while (fgets(line, sizeof line, f) != NULL)
        whole += strcmp(line, "a line 12345 in one piece\n") == 0;
    fclose(f);
    remove("/lines");
    mkdir("/etc", 0755);
    f = fopen("/etc/passwd", "w");
    fputs("root:x:0:0::/root:/bin/sh\nme:x:1:1::/home/me:/bin/sh\n", f);
    fclose(f);
    struct passwd u, *found;
    char buf[1024];
    int e = getpwnam_r("me", &u, buf, sizeof buf, &found);
    printf("malloc: %d; lines: %d; %d %s\n", good, whole, e, found == &u ? u.pw_dir : "nobody");
}

/* ---- Signals ---- */

static volatile pthread_t took;
static volatile int came;

static void takes_signal(int sig) {
    took = pthread_self();
    came = sig;
}

static void *waits_signal(void *arg) {
    sigset_t set;
    sigemptyset(&set);
    pthread_sigmask(SIG_SETMASK, &set, NULL);
    sem_post(arg);
    while (came == 0)
        rest(2);
    return NULL;
}

static void *spins(void *arg) {
    sem_post(arg);
    for (;;) {
    }
}

static void *waits_set(void *arg) {
    int sig = 0;
    int e = sigwait(arg, &sig);
    return (void *)(__tword)(e == 0 ? sig : -1);
}

static void signals(void) {
    pthread_t t, u;
    sigset_t set, old;
    signal(SIGUSR1, takes_signal);
    sigemptyset(&set);
    sigaddset(&set, SIGUSR1);
    pthread_sigmask(SIG_BLOCK, &set, &old);
    start(&t, waits_signal, &sem);
    sem_wait(&sem);
    kill(getpid(), SIGUSR1);      /* only the other one does not block it */
    pthread_join(t, NULL);
    printf("kill: taken by the one that does not block it: %d\n", took == t);
    came = 0;
    start(&t, waits_signal, &sem);
    start(&u, waits_signal, &sem);
    sem_wait(&sem);
    sem_wait(&sem);
    pthread_kill(u, SIGUSR1);
    pthread_join(t, NULL);
    pthread_join(u, NULL);
    printf("pthread_kill: %d\n", took == u);
    void *r;
    start(&t, waits_set, &set);
    rest(5);
    kill(getpid(), SIGUSR1);
    pthread_join(t, &r);
    struct timespec soon = {0, 5000000};
    int e = sigtimedwait(&set, NULL, &soon);
    printf("sigwait: %d; then %d %s\n", (int)(__tword)r == SIGUSR1, e, strerror(errno));
    pthread_sigmask(SIG_SETMASK, &old, NULL);

    /* A process stops, goes on and ends as a whole. */
    int status;
    fflush(stdout);
    pid_t child = fork();
    if (child == 0) {
        start(&t, spins, &sem);
        start(&u, spins, &sem);
        for (;;)
            pause();
    }
    rest(40);
    kill(child, SIGSTOP);
    waitpid(child, &status, WUNTRACED);
    int stopped = WIFSTOPPED(status);
    kill(child, SIGCONT);
    waitpid(child, &status, WCONTINUED);
    int goes = WIFCONTINUED(status);
    kill(child, SIGTERM);
    waitpid(child, &status, 0);
    printf("a process of three: stops %d, goes on %d, ends by %d\n", stopped, goes,
           WIFSIGNALED(status) ? WTERMSIG(status) : -1);
}

/* ---- Processes ---- */

static void *execs(void *arg) {
    (void)arg;
    execl("/bin/sh", "sh", "2", (char *)NULL);
    exit(99);
}

static void *exits(void *arg) {
    (void)arg;
    exit(7);
}

static void *overflows(void *arg) {
    volatile char a[1000];
    a[0] = (char)(__tword)arg;
    void *r = overflows((void *)((__tword)arg + 1));
    a[1] = a[0];
    return a[1] == 77 ? NULL : r;
}

static void *forks(void *arg) {
    int status;
    pid_t child = fork();
    if (child == 0) {
        /* It has one thread, and a heap that works; and may start more. */
        pthread_t t;
        free(malloc(100));
        start(&t, allocates, (void *)9);
        void *r;
        pthread_join(t, &r);
        exit(strcmp(r, "good") == 0 ? 3 : 4);
    }
    waitpid(child, &status, 0);
    *(int *)arg = WEXITSTATUS(status);
    char *const argv[] = {"sh", "5", NULL};
    char *const envp[] = {NULL};
    if (posix_spawn(&child, "/bin/sh", NULL, NULL, argv, envp) == 0) {
        waitpid(child, &status, 0);
        *(int *)arg += 10 * WEXITSTATUS(status);
    }
    return NULL;
}

static int child_that(void *(*f)(void *), int first_leaves) {
    int status;
    fflush(stdout);
    pid_t child = fork();
    if (child == 0) {
        pthread_t t, u;
        start(&u, spins, &sem);
        if (first_leaves)
            pthread_detach(u);
        start(&t, f, NULL);
        if (first_leaves)
            pthread_exit(NULL);
        for (;;)
            pause();
    }
    waitpid(child, &status, 0);
    return WIFSIGNALED(status) ? 1000 + WTERMSIG(status) : WEXITSTATUS(status);
}

static void *says(void *arg) {
    pthread_join(arg, NULL);      /* the first thread */
    printf("the last one ends the process\n");
    return NULL;
}

static void processes(void) {
    int e = child_that(execs, 0);
    printf("exec: %d\n", e);
    e = child_that(exits, 1);
    printf("exit: %d\n", e);
    e = child_that(overflows, 0);
    printf("a stack that grows too far: %d\n", e == 1000 + SIGSEGV);
    pthread_t t[3];
    int got[3];
    for (int i = 0; i < 3; i++)
        start(&t[i], forks, &got[i]);
    for (int i = 0; i < 3; i++)
        pthread_join(t[i], NULL);
    printf("fork and spawn: %d %d %d\n", got[0], got[1], got[2]);
}

int main(int argc, char **argv) {
    if (argc > 1)
        return atoi(argv[1]);     /* the program that a thread runs */
    mutexes();
    conditions();
    others();
    of_its_own();
    library();
    signals();
    processes();
    pthread_t t;
    start(&t, says, pthread_self());
    pthread_detach(t);
    pthread_exit(NULL);
}
