/* faults.c: what a program that faults gets (ADR-0079). Each case runs in a
   child, whose end the parent tells. */
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/wait.h>
#include <unistd.h>

static void leave(int s) {
    printf("caught %d, ", s);
    fflush(stdout);
    _exit(s);
}

static void go_on(int s) {
    printf("caught %d, ", s);
    fflush(stdout);
}

static volatile int faults;
static long page;                 /* where the heap ends */

/* Gives the memory that the instruction wanted, so that it goes on. */
static void grow(int s) {
    (void)s;
    faults++;
    sbrk(4374);
}

static void null(void) {
    *(volatile char *)0 = 1;
}

static void null_again(int s) {
    (void)s;
    null();
}

static volatile int none = 0;

static void divide(void) {
    volatile __tword one = 1;
    one = one / (__tword)none;
}

static void misaligned(void) {
    static __tword words[2];
    volatile __tword at = (__tword)words + 1;
    *(volatile __tword *)at = 1;
}

static void overflow(void) {
    volatile char pad[500];
    pad[0] = 1;
    overflow();
    pad[1] = 1;
}

/* Runs the instruction whose first tryte is t and whose others are 0. The
   strings of a program are in its text segment, which can be executed
   (ADR-0027). */
static void execute(const char *t) {
    /* The word is at 0, 4 and 8, one of which is a multiple of 3. */
    while ((__tword)t % 3 != 0)
        t = t + 4;
    void (*f)(void) = (void (*)(void))(__tword)t;
    f();
}

static void breakpoint(void) {
    execute("\365\0\0\0\365\0\0\0\365\0\0");
}

static void illegal(void) {
    execute("\0\0\0\0\0\0\0\0\0\0");
}

static void touch(void) {
    page = (long)sbrk(0);
    *(volatile char *)(page + 2187) = 1;
    _exit(faults);
}

static void run(const char *what, void (*f)(void), int sig, sighandler_t h, int block) {
    printf("%s: ", what);
    fflush(stdout);
    if (fork() == 0) {
        if (sig != 0)
            signal(sig, h);
        if (block) {
            sigset_t set;
            sigemptyset(&set);
            sigaddset(&set, block);
            sigprocmask(SIG_BLOCK, &set, NULL);
        }
        f();
        _exit(99);
    }
    int st;
    wait(&st);
    if (WIFSIGNALED(st))
        printf("signal %d\n", WTERMSIG(st));
    else
        printf("exit %d\n", WEXITSTATUS(st));
}

int main(void) {
    run("null", null, SIGSEGV, leave, 0);
    run("null, not caught", null, 0, SIG_DFL, 0);
    run("null, ignored", null, SIGSEGV, SIG_IGN, 0);
    run("null, blocked", null, SIGSEGV, leave, SIGSEGV);
    run("null in the handler", null, SIGSEGV, null_again, 0);
    run("stack overflow, caught", overflow, SIGSEGV, leave, 0);
    run("divide by zero", divide, SIGFPE, leave, 0);
    run("divide by zero, not caught", divide, 0, SIG_DFL, 0);
    run("misaligned", misaligned, SIGBUS, leave, 0);
    run("breakpoint", breakpoint, SIGTRAP, leave, 0);
    run("illegal instruction", illegal, SIGILL, leave, 0);
    run("a handler that returns once", touch, SIGSEGV, grow, 0);
    run("abort", abort, 0, SIG_DFL, 0);
    run("abort, ignored", abort, SIGABRT, SIG_IGN, 0);
    run("abort, blocked", abort, 0, SIG_DFL, SIGABRT);
    run("abort, caught", abort, SIGABRT, go_on, 0);
    return 0;
}
