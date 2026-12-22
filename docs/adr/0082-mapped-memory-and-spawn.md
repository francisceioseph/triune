# ADR-0082: Map files and shared memory, and start programs without copying the process

- **Status:** Proposed
- **Date:** 2026-12-21
- **Affects:** [os/interface.md](../../os/interface.md) §1, §2 and §4, the kernel, the C library, `TOProcess` and the shell of Triune OS; changes the address space of [ADR-0028](0028-triune-os-kernel.md) and the way [ADR-0039](0039-tobjc-processes-and-the-shell.md) runs programs

## Context

Processes share nothing but pipes and files. A window server needs memory that it and its clients both see. A program that reads a large file copies it, and one that makes code has nowhere to put it.

[ADR-0080](0080-pages-when-touched.md) gave address spaces regions, and promises memory when it is asked for. `fork` must then promise a second copy of all that a process may write, though the child most often runs a program at once. A process with a large heap cannot start `ls`.

## Decision

**`mmap`** (222), **`munmap`** (215), **`mprotect`** (226) and **`msync`** (227), with Linux's numbers and values. `mmap` has six arguments, where the interface had room for five: the sixth goes in `t0`.

**One copy of a file.** While a file is mapped, its pages in memory are what it holds. `read` and `write` use them, so that a mapping and a descriptor never disagree. They go back to the disk with `msync`, and when they are unmapped. A page and a block are both 2187 trytes, and a block holds one octet in each tryte: nothing is converted. A page that holds a tryte that is no octet cannot be written, and `msync` says so with `EINVAL`.

**No surprise later.** The memory is promised by `mmap`; that of a shared file once, however many map it. A page that is the first of a hole gets its block when it is first written, so a full disk is a `SIGBUS` then and not a loss at the end.

**A page is written or executed, not both.** `mmap` and `mprotect` refuse the two together with `ENOTSUP`, the error POSIX has for it. A program that makes code writes it, then calls `mprotect`. An error that lets someone write to memory then does not let them run what they wrote.

**Addresses.** The heap ends below `0h3400000`. `mmap` gives addresses from `0h3700000` to the page under the stack. What is between is for the shared libraries, later in M23.

**`posix_spawn`** and `posix_spawnp` start a program in a child that borrows the parent's memory. The parent waits until the child runs the program or fails. The kernel's part is `clone` with `CLONE_VM` and `CLONE_VFORK`; the library gives the child a stack of its own, and an error of the child, such as a file that is not there, is the result of the call.

**`TOProcess.spawn(_:inGroup:)`** gives this to TObjC. `sh` uses it for commands without assignments or redirections, and the kit for the programs that a window runs. A command that changes something first still runs in a copy of the shell, which reports its own errors as ADR-0039 wants.

## Alternatives considered

### Keep the pages of a mapping apart from `read` and `write`

Simpler for the kernel, and POSIX allows a program to see old data until `msync`. But every system today keeps one copy, and programs count on it.

### Allow pages that are written and executed

Linux does. Programs that need it are few and older; OpenBSD and Apple's systems refuse it, and those programs were changed.

### A system call that spawns

The kernel would read a list of actions, as `posix_spawn` of macOS does. `clone` with two flags does the same with what is there, and threads will use one of them.

### `sh` spawns always, and pipelines too

The redirections would have to become file actions, and their errors lose the file's name. With copy-on-write a `fork` of the shell copies few pages, so there is little to gain.

## Consequences

- A program can start others however large its heap is.
- Every `read` and `write` of a file looks whether it is mapped: one comparison.
- A process may have at most 48 regions, and the system at most 81 programs and mappings in memory.
- A child of `clone` with the borrowed memory that never runs a program stops its parent, which only `SIGKILL` ends.
- Files are not kept in memory once nothing maps them. A cache for all files belongs to M24.
