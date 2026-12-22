# ADR-0090: Descriptors: directories, calls that do not wait, and `select`

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** [os/interface.md](../../os/interface.md) §2, §3 and §6, the kernel, the C library, the fuzzer

## Context

A program that serves several others waits for all of them at once, and must never wait in a `read` or a `write` meanwhile. A program that walks a tree of folders safely holds a descriptor for each and names files relative to it. Triune OS had the calls of Linux for both, but refused what these programs need: a directory descriptor, `O_NONBLOCK`, a mask in `ppoll`. It had no `fcntl`, `select` or `sysconf`.

Two limits were also below what POSIX asks: 16 descriptors for a process, where it says 20, and writes to a pipe that could mix with those of others.

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

- **Directory descriptors.** Every call with a `dirfd` takes one: a path without a `/` first starts there. `fchdir` goes to one. `utimensat` without a path means the file of the descriptor, as Linux has it, for `futimens`. `faccessat2` (439) adds `AT_EACCESS`.
- **`fcntl`** (25) with `F_DUPFD`, `F_DUPFD_CLOEXEC`, `F_GETFD`, `F_SETFD`, `F_GETFL` and `F_SETFL`. There are no record locks.
- **`O_NONBLOCK`** belongs to the open file, as `O_APPEND` does, so all its descriptors share it. A call on a pipe, a terminal, a master or the pointer that would wait gives `EAGAIN`. Files on the disk ignore it.
- **`PIPE_BUF` is 512**, the least that POSIX allows. A write of so many octets goes in whole: it waits, or gives `EAGAIN`, until all of it fits.
- **`ppoll`** takes at most 64 entries, passes over negative descriptors, and takes a mask. A pipe is writable with room for `PIPE_BUF` octets. It says `POLLHUP` at the end of a pipe that is read, and `POLLERR` at the end of one that is written. What is new in a pipe wakes it at once, and not at the next tick.
- **A key that sends a signal goes into a full pseudo-terminal**, since a program that reads nothing could not be stopped otherwise.
- **32 descriptors** for a process and 128 open files in the system.
- **The C library** has `select` and `pselect` over `ppoll`, for descriptors under 64; `sysconf`, `pathconf` and `fpathconf`, which know the limits by themselves; the `…at` functions, `fdopendir`, `rewinddir` and `fdopen`; and the letters `b`, `e` and `x` in the mode of `fopen`.

`_POSIX_VERSION` is 200809. It tells ports which names to expect, and does not claim that all of that edition is here. [os/posix.md](../../os/posix.md) says what is missing.

## Alternatives considered

### `select` in the kernel

Linux has a call for it. The library can say the same with `ppoll`, and the kernel looks at one kind of list.

### `epoll` or `kqueue`

They cost less with thousands of descriptors. A process here has 32.

### Record locks of `fcntl`

Few programs need them, and they belong to a process and a file rather than to a descriptor, which surprises even those that use them. A program that asks gets `EINVAL`, and not a lock that locks nothing.

### `PIPE_BUF` of 2048

The pipe holds 2100 octets, so a pipe would be writable only when almost empty, and a writer and a reader would take turns with the whole pipe.

## Consequences

- A program that keeps reading after `EAGAIN` without `poll` uses the processor and gets nothing done, as anywhere.
- A child that sets `O_NONBLOCK` on a terminal sets it for its parent too, as in every Unix.
- `dup2` of a descriptor above 15 is possible, so the bound of tests and of the fuzzer moved.
- Each process takes 16 words and 16 octets more in the kernel, and the table of files is twice as long.
