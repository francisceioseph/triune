/* The registers of real numbers belong to the process (ADR-0103): over turns,
   signals, fork, execve and longjmp. The assembly is in reals.s. */
#include <setjmp.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/wait.h>
#include <unistd.h>

void fill(int n);
int wrong(int n, int step);
int hold(int n, void (*f)(int turns), int turns);
void fill_g(int n);
int wrong_g(int n);
void malformed(void);

static volatile int handled;
static jmp_buf env;

static void spin(int turns) {
    for (volatile int i = 0; i < turns; i++)
        ;
}

static void handler(int sig) {
    (void)sig;
    handled++;
    fill(-1000 - handled);
}

static void illegal(int sig) {
    _exit(sig);
}

static int reap(pid_t pid) {
    int status = 0;
    waitpid(pid, &status, 0);
    return WIFEXITED(status) ? WEXITSTATUS(status) : 1000 + WTERMSIG(status);
}

static void send(int unused) {
    (void)unused;
    raise(SIGUSR1);
}

static pid_t child;

static void split(int unused) {
    (void)unused;
    child = fork();
    spin(20000);
}

/* Several processes take turns, some without real numbers. */
static void turns(void) {
    pid_t pids[6];
    for (int i = 0; i < 6; i++) {
        pids[i] = fork();
        if (pids[i] == 0) {
            if (i % 3 == 2) {
                spin(60000);
                _exit(wrong(0, 0));
            }
            _exit(hold(100 * i, spin, 60000));
        }
    }
    printf("turns:");
    for (int i = 0; i < 6; i++)
        printf(" %d", reap(pids[i]));
    printf("\n");
}

/* A child sends signals while the registers are in use. */
static void interrupted(void) {
    pid_t parent = getpid();
    pid_t pid = fork();
    if (pid == 0) {
        for (int i = 0; i < 20; i++) {
            kill(parent, SIGUSR1);
            spin(3000);
        }
        _exit(0);
    }
    int before = handled;
    int bad = hold(700, spin, 150000);
    reap(pid);
    printf("interrupted: %d, by more than one: %d\n", bad, handled - before > 1);
}

/* f runs in a process that has not used the registers. */
static int fresh(int (*f)(void)) {
    pid_t pid = fork();
    if (pid == 0)
        _exit(f());
    return reap(pid);
}

static int first_in_handler(void) {
    raise(SIGUSR1);
    return wrong(0, 0);
}

static int bad_instruction(void) {
    signal(SIGILL, illegal);
    malformed();
    return 0;
}

static int jump(void) {
    fill_g(50);
    if (setjmp(env) == 0) {
        fill_g(90);
        longjmp(env, 1);
    }
    return wrong_g(50);
}

int main(int argc, char **argv) {
    if (argc > 1)
        return wrong(0, 0);
    signal(SIGUSR1, handler);
    printf("a handler uses them first: %d\n", fresh(first_in_handler));
    printf("a bad instruction: %d\n", fresh(bad_instruction));
    printf("at first: %d wrong\n", wrong(0, 0));
    turns();
    printf("a signal: %d\n", hold(300, send, 0));
    interrupted();
    int bad = hold(400, split, 0);
    if (child == 0)
        _exit(bad);
    printf("fork: %d, %d\n", bad, reap(child));
    printf("longjmp: %d\n", jump());
    pid_t pid = fork();
    if (pid == 0) {
        fill(5);
        execl("/bin/sh", "sh", "again", (char *)NULL);
        _exit(99);
    }
    printf("execve: %d\n", reap(pid));
    return 0;
}
