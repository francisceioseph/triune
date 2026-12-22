# ADR-0079: Make a fault a signal that a program may catch

- **Status:** Accepted; [ADR-0081](0081-growing-stack.md) lets a program catch a stack that overflows
- **Date:** 2026-12-21
- **Affects:** [os/interface.md](../../os/interface.md) §1 and §2, the kernel and the C library of Triune OS; replaces the rule about faults of [ADR-0045](0045-signals-and-process-groups.md)

## Context

[ADR-0045](0045-signals-and-process-groups.md) ended a process at every fault with `SIGSEGV`, even with a handler, "because returning to the faulting instruction would fault again". But a handler need not return. A program may save its data and leave, or `longjmp` to a safe place. An editor, a test runner and the runtime of a language do so. It may also mend the cause and return.

A division by zero ended with `SIGSEGV` too, so its parent could not tell what went wrong. And `abort` was `_exit(134)`: no signal, although C11 §7.22.4.1 says that it raises `SIGABRT`.

## Decision

- **Each exception has a signal**, as on Linux: *illegal-instruction* `SIGILL`, *breakpoint* `SIGTRAP`, a misaligned address or *invalid-octet* `SIGBUS`, *integer-divide-by-zero* `SIGFPE`, and access and page faults `SIGSEGV`.
- **A handler takes it** if there is one and the signal is not blocked. When the handler returns, the instruction runs again: one that mended nothing faults again.
- **Otherwise the process ends** with that signal, and the kernel says why on the console, as before. This includes a process that ignores or blocks the signal: it cannot go on.
- **A stack that overflows ends the process.** The handler runs on the same stack, which has no room. `sigaltstack` comes with the memory work of M23.
- **`abort`** unblocks `SIGABRT` and raises it. If it was ignored, or its handler returns, `abort` restores the default and raises it again. The status that a shell shows is 134 (= 128 + 6), as before.

## Alternatives considered

### Keep every fault fatal

It is simple, and a program that faulted may have damaged its data. But POSIX programs expect the handler, and the machinery to deliver it is there.

### Skip the instruction when the handler returns

The program would go on with a wrong value in a register. No other system does it.

## Consequences

- A handler that returns without mending anything loops for ever. Ctrl-C ends it, as on other systems.
- A handler does not learn the address of the fault: that needs `SA_SIGINFO`, planned for M25.
- `sh` reports a division by zero as "killed by signal 8".
