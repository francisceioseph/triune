# ADR-0081: Let the stack grow, and give signal handlers a stack of their own

- **Status:** Proposed
- **Date:** 2026-12-21
- **Affects:** [os/interface.md](../../os/interface.md) §1, §2 and §5, the kernel and the C library of Triune OS; replaces the rule about stacks of [ADR-0079](0079-faults-are-signals.md)

## Context

[ADR-0028](0028-triune-os-kernel.md) gave each process a stack of 8 pages, 17 496 trytes. Programs written elsewhere expect far more: Linux gives 8 MiB. A recursive parser or a large local array ends with `SIGSEGV`, and every process pays for the 8 pages even when it uses one.

[ADR-0079](0079-faults-are-signals.md) made faults signals, but a stack that overflows could not be caught: the handler needs the stack that has no room.

Pages are now given when they are touched ([ADR-0080](0080-pages-when-touched.md)), so both can change.

## Decision

**Growth.** A stack starts with the pages that the arguments need. An access below it, down to 243 pages (= 531 441 trytes) under `0h4000000`, makes it reach there. It never shrinks. The page under the limit is never mapped, so that a stack that overflows faults instead of writing to the heap.

**Memory.** The stack's pages are promised as it grows. This is the one place where a process may end for lack of memory: if a page cannot be promised, the access is a fault, `SIGSEGV`. Promising 243 pages for each process would leave room for few processes.

**`sigaltstack`** (132) gives a process another stack, of at least `MINSIGSTKSZ` = 2048 trytes. A handler installed with `SA_ONSTACK` runs on it, unless the process is there already. The handler may return, end the process, or leave with `longjmp`. `fork` keeps the other stack and `execve` forgets it.

## Alternatives considered

### A larger stack of a fixed size

It needs no growth. But with strict promises each process would hold it all, as much as it is likely to need at the worst.

### Grow only near the stack pointer

Older systems refuse an access far below `sp`, which finds some wild pointers. A function with a large array may touch its far end first, and system calls touch the stack for the program; the exceptions would need as many rules as they find errors.

## Consequences

- The shell's own limit on calls inside each other follows the new size: 30 times deeper.
- A small program holds one page of stack instead of eight.
- A program that recurses without end uses 243 pages before it stops.
- The limit cannot be asked for or changed: there is no `getrlimit` yet.
