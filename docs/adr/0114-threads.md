# ADR-0114: Threads share a process, and wait on words

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** [spec §11.4](../../spec/11-c-abi.md#114-registers) and §11.8, the kernel of Triune OS, [os/interface.md](../../os/interface.md), `<pthread.h>`, `<semaphore.h>`

## Context

Programs run on several harts at once ([ADR-0113](0113-one-lock-and-a-fair-scheduler.md)), but one program could not: a process was both what has memory and files, and what runs. Software for POSIX expects `<pthread.h>`, and the structured concurrency of Triune Objective-C, which comes next, needs something to run on.

[Spec §11.8](../../spec/11-c-abi.md#118-open-questions) left open what `tp` is for.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**A process has threads.** The process has the memory, the files, the user, the handlers of signals and the nice value. A thread has the registers, a kernel stack, the blocked signals and its share of the harts. The scheduler knows only threads, so a process with three threads gets three shares. All processes together have at most 81 threads. A thread gets its kernel stack, 3 pages, when it is made: 81 of them reserved for good were 9 % of the memory of a small machine, and Paint no longer opened its own files there. The next thread in the same place uses the stack again, and the kernel takes it back when memory is short. The stacks lie at root entry −1 of every table, each above a page with nothing in it, so one that overflows is a fault in the kernel and no longer writes over the next.

**`clone` makes a thread** with the flags that Linux programs use for one, 4 001 536, and no other set. `exit` (93) ends the thread, and `exit_group` (94) the process. A process ends with its last thread.

**A lock is a word.** Threads change it with `LR.W` and `SC.W`, and call the kernel only to wait and to wake: `futex`, with `FUTEX_WAIT`, `FUTEX_WAKE` and an absolute time. The word is a machine word, not 32 bits as in Linux, since that is what one instruction changes as a whole. The kernel knows a word by its place in memory, so a lock in memory that processes share works between them.

**The locks of the C library have three values:** 0 is free, 1 is taken, and −1 is taken with somebody waiting. Only who finds −1 calls the kernel. Two of the values are the usual ones, and the third needs no second word.

**`tp` holds the address of the thread's record**, whose first member is `errno`. The record is part of the environment, and not of the ABI: a compiler has no thread-local variables yet. `__builtin_thread_pointer()` gives `tp` to C ([spec §11.7](../../spec/11-c-abi.md#built-in-functions)); the kernel finds its hart with it. `gp` stays open.

**Signals.** One that is sent to a process waits there, and the first thread that does not block it takes it. One that a thread causes, or that `tgkill` sends, is its own. What a signal does by default, it does to the whole process. `rt_sigtimedwait` takes a blocked signal without a handler.

**`execve` and the end of a process end the other threads first.** Each ends when it next leaves the kernel, or at once if it waits. `fork` copies only the thread that calls it.

**There is no cancellation.** `pthread_cancel` is missing, and so `sysconf(_SC_THREADS)` stays −1. Every waiting call of the C library would have to look before and after. The language that comes next has a better answer: a task asks whether it was cancelled.

**One thread pays almost nothing.** The library takes its own locks only after a second thread was made. Until then it looks at one word. A program without threads is some 600 octets larger, for the lock that `exit` may take. Measured against the kernel before, the desktop and the editor cost the same within 1 %, and a shell that starts many programs up to 6 % more, since a new process copies a little more.

## Alternatives considered

### Threads that only the library knows

The library switches between them, and the kernel sees one process. This is cheap and simple, but they never run on two harts, and one that waits for the disk stops all.

### Processes that share memory

`clone` in Linux makes no difference between a thread and a process: each has a number, and a group of them is what POSIX calls a process. The split came later, and left marks: which number does `kill` mean, who is the parent, whose user is changed. Two kinds of records say it once.

### Locks in the kernel

A call for each lock costs hundreds of instructions; the word costs about twenty. The word needs a kernel that looks at it again before a thread sleeps, which is the whole of `futex`.

## Consequences

- Positive: `<pthread.h>` and `<semaphore.h>` for software of others, on all harts.
- Positive: `<stdio.h>` and `malloc` may be used by all threads. A stream belongs to one thread at a time.
- Negative: threads that take the same lock wait for each other: `malloc` has one for all.
- Negative: a thread takes 29 pages, 27 of them its stack, unless it asks for less; the kernel promises that memory when the thread is made.
- Neutral: `errno` is a macro, as POSIX allows. A program that declares `extern int errno` itself does not link.
