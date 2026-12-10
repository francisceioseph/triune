/* <signal.h>: only kill; Triune OS ends a process on any signal. */
#ifndef _SIGNAL_H
#define _SIGNAL_H
#include <sys/types.h>
#define SIGKILL 9
#define SIGSEGV 11
#define SIGTERM 15
int kill(pid_t pid, int sig);
#endif
