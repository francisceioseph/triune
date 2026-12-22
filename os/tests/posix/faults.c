/* faults.c: what a program that faults gets (ADR-0079). Each case runs in a
   child, whose end the parent tells. */
#include <setjmp.h>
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
    volatile char pad[2000];
    pad[0] = 1;
    overflow();
    pad[1] = 1;
}

/* Gives the handler of SIGSEGV a stack of its own. */
static void other_stack(void) {
    static char room[SIGSTKSZ];
    stack_t ss = {room, 0, sizeof room};
    sigaltstack(&ss, NULL);
    struct sigaction act = {leave, SA_ONSTACK, NULL, 0};
    sigaction(SIGSEGV, &act, NULL);
}

static void overflow_on_another(void) {
    other_stack();
    overflow();
}

static jmp_buf safe;
static int jumps;

static void escape(int s) {
    stack_t ss;
    sigaltstack(NULL, &ss);
    printf("caught %d on stack %d, ", s, ss.ss_flags == SS_ONSTACK);
    fflush(stdout);
    longjmp(safe, 1);
}

/* Goes on after each of two overflows. */
static void overflow_and_go_on(void) {
    other_stack();
    struct sigaction act = {escape, SA_ONSTACK | SA_NODEFER, NULL, 0};
    sigaction(SIGSEGV, &act, NULL);
    setjmp(safe);
    if (jumps == 2)
        _exit(jumps);
    jumps++;
    overflow();
}

static int deep(int n) {
    volatile char pad[1000];
    pad[n % 1000] = (char)(n % 100);
    return n == 0 ? 0 : 1 + deep(n - 1) + pad[n % 1000] - n % 100;
}

/* About 450 000 trytes of stack, and a frame of 30 pages touched at its far
   end first. */
static void large(void) {
    volatile char pad[30 * 2187];
    pad[0] = 1;
    _exit(deep(400) / 100 + pad[0]);
}

/* The page under the largest stack is never there. */
static void under(void) {
    sbrk(1549148328 - (long)sbrk(0));
    *(volatile char *)1549148330 = 1;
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
    run("stack overflow, on another stack", overflow_on_another, 0, SIG_DFL, 0);
    run("stack overflow, twice", overflow_and_go_on, 0, SIG_DFL, 0);
    run("a large stack", large, 0, SIG_DFL, 0);
    run("under the stack", under, 0, SIG_DFL, 0);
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
