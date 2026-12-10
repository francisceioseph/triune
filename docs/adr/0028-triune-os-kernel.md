# ADR-0028: Build Triune OS as a monolithic kernel in Tri-C, with Linux system call numbers and a split address space

- **Status:** Accepted
- **Date:** 2026-12-09
- **Affects:** a new `os/` directory, spec §11.7, `tricc`, the roadmap

## Context

Milestone M4 boots Triune OS to a shell prompt ([roadmap](../architecture/roadmap.md#m4-triune-os)). The machine is ready: privilege modes and traps ([ADR-0023](0023-privileged-architecture.md)), paging ([ADR-0024](0024-virtual-memory-and-atomics.md)), the full platform and its firmware ([ADR-0025](0025-full-platform-and-firmware.md)), interrupts and a disk ([ADR-0026](0026-interrupt-controller-and-disk.md)) and an executable format ([ADR-0027](0027-executable-format.md)). The M3 demo already switches between processes in mode U.

The project owner chose, when planning M4, a kernel written in Tri-C with as little assembly as possible, Linux's system call numbers and error values, and a document for the OS's interface that lives outside `spec/`. Asked whether to follow MINIX, the owner agreed to a monolithic kernel in the style of xv6, with MINIX's kind of file system and a modular layout. The owner then asked for phases 3 to 6 without stopping, leaving these ADRs *Proposed* for review.

This ADR settles the kernel's structure and the interface between it and programs. The file system is [ADR-0029](0029-triune-os-file-system.md).

## Decision

### Structure

The kernel is **monolithic**: processes, memory, files and drivers run in mode S, in one address space, and call each other directly. Its source is in `os/kernel/`, in Tri-C, split into modules with narrow interfaces, in the spirit of MINIX's servers:

| Module | Role |
|--------|------|
| `start.s` | entry, trap vectors, context switch, firmware calls: the only assembly |
| `main.c` | boot: memory, devices, the first process |
| `kalloc.c` | the free list of physical pages |
| `vm.c` | page tables, copying to and from user memory |
| `proc.c` | processes, `fork`, `exit`, `wait`, sleep and wakeup, the scheduler |
| `trap.c` | traps from U and S, interrupts, the timer |
| `syscall.c`, `sysproc.c`, `sysfile.c` | the system call table and the calls |
| `exec.c` | loading an executable |
| `console.c`, `disk.c` | drivers: the console with a line discipline, the disk |
| `bio.c`, `fs.c`, `file.c`, `pipe.c` | the block cache, the file system, open files, pipes |
| `printf.c`, `string.c` | kernel output and memory routines |

The kernel is linked at `0h2000` (= 39366), as every kernel of the full platform is.

### Address spaces

Every page table has the same **kernel half** and its own **user half**, split at the root table:

- Root entry 0 covers pages −265 720 … 265 720, that is addresses −581 131 826 … 581 131 826. The kernel maps it to the same physical addresses, without `U`: RAM and the device pages. Every process's root table points entry 0 at one shared table, so the kernel is mapped in every address space and a trap needs no change of `satp`.
- Every other root entry belongs to the process. Programs are linked at `0h3000000` (= 1162261467), page 3¹² = 531441, in root entry 1.

| Region | Addresses |
|--------|-----------|
| text segment | from `0h3000000` (= 1162261467) |
| data segment, then the heap that `brk` grows | from the next page |
| stack, 8 pages (17 496 trytes), growing down | below `0h4000000` (= 1549681956) |

The kernel reads and writes user memory only through `copyin` and `copyout`, which walk the process's page table in software. A bad pointer from a program becomes `EFAULT`, never a fault in the kernel.

RAM MUST end at or below 581 131 827, the first address of root entry 1; the default RAM of TVM ends far below it.

### Traps

- While a process runs in U, `sscratch` holds the address of its **trap frame**, and `stvec` points at `uservec`, which saves every register there and switches to the process's kernel stack.
- While the kernel runs, `stvec` points at `kernelvec`, which saves the caller-saved registers on the current stack.
- The S timer interrupt, through the firmware's `set_timer`, preempts a process every 20 000 ticks. S external reaches the console and disk drivers through the interrupt controller.

### System calls

A program calls the kernel with `ECALL`: the number in `a5`, up to five arguments in `a0` … `a4`, the result in `a0`. This is the convention of the firmware's services ([§9.10](../../spec/09-platform.md#services)).

- Every argument and result is one word. A C `long` or pointer argument is passed as its value: the C library converts it to a word before the call.
- A call that fails returns −*errno*, with Linux's values, as Linux does.
- The numbers are those of Linux's generic table, which RISC-V uses. A call keeps Linux's meaning, restricted where `os/interface.md` says so: `openat` accepts only `AT_FDCWD`, `clone` only the flags of `fork`, and so on.

The calls, their restrictions, the layout of `struct stat` and `struct linux_dirent64`, and the state in which a program starts are in [`os/interface.md`](../../os/interface.md), a normative document of the OS.

### Program start

`execve` maps the executable's segments and the stack, copies the argument strings and an `argv` array of 8-octet pointers ([spec §11.2](../../spec/11-c-abi.md#112-pointers)) to the top of the stack, and starts the program at its entry with `a0` = `argc`, `a1` = `argv`, `a2` = 0 (no environment) and `sp` a multiple of 24 below them.

### Pointers and words in Tri-C

A kernel turns addresses into page numbers and back all the time. Tri-C today forbids a cast between a pointer and a ternary type, and a cast through `long` costs a split into two halves and a join. Spec §11.7 changes: a pointer converts to and from `__tword` by a cast, keeping the address. Casts between pointers and `__trit` or `__tryte` stay forbidden.

## Alternatives considered

### A microkernel, as MINIX

Drivers and the file system as processes that exchange messages. It isolates faults and teaches IPC. But a `read` would take several messages and context switches, TVM runs a few million instructions a second, and IPC and user-mode drivers would come before anything runs. A later milestone can move drivers out of the kernel.

### A kernel in assembly

The M3 demo is in assembly. A file system and a scheduler in assembly would be long and hard to read, and would not use `tricc`, which the project built for this.

### A trampoline page and a separate kernel page table, as xv6

xv6 switches `satp` on every trap so that user space can use all of the low addresses. The root split costs nothing on TRIUNE: a root entry spans 3¹⁸ pages, and the address space is large.

### Triune's own system call numbers

Numbers chosen from scratch could be ordered by topic. Linux's numbers and error values make ported C code and its documentation work unchanged, as the firmware's errors already do ([§9.10](../../spec/09-platform.md#services)).

### Arguments in `a0` … `a5` and the number in `a7`, as Linux on RISC-V

TISA has `a0` … `a5` only. The number goes in `a5`, as for the firmware, which leaves five arguments: enough for every call Triune OS offers.

## Consequences

- Programs for Triune OS are linked with `tld --exec --text 0h3000000`.
- A process cannot use addresses below `0h3000000`, nor negative ones; null pointers and small offsets from them fault.
- The kernel trusts nothing it reads from user memory: every buffer goes through `copyin` or `copyout`.
- Spec §11.7 gains the pointer-to-`__tword` cast, so `tricc` changes with it.
- No signals beyond termination by `kill`, no threads, no users and permissions in the first version. `os/interface.md` lists what is missing against POSIX.
