# ADR-0080: Give memory when it is touched, copy it when it is written, and promise it before

- **Status:** Proposed
- **Date:** 2026-12-21
- **Affects:** [os/interface.md](../../os/interface.md) §1, §2 and §4, the kernel of Triune OS

## Context

[ADR-0028](0028-triune-os-kernel.md) gave the kernel the simplest memory there is. `execve` reads every page of a program from the disk before it starts, and `fork` copies every page of data, though most children call `execve` at once and lose the copy. A shell script pays for both at each command.

Two ideas that every Unix has had since the 1980s remove the work: **demand paging**, which gives a page when a program first touches it, and **copy-on-write**, which lets two processes use one page until one of them writes to it. Both raise a question. A process may hold far more memory than there is, as long as it does not touch it. What happens when it does?

- Linux by default gives what is asked, and kills a process when memory runs out.
- Solaris, and Windows, promise memory before they give it, and refuse what they could not keep.

The project owner chose the second when planning M23.

## Decision

**Address spaces.** A process has a `struct space`: a page table, and a list of regions, each a range of whole pages with its access and where its pages come from, zeros or an executable. Processes can share a space, which `posix_spawn` and threads will need.

**Faults.** A page fault, or a system call that needs an address of the program, asks `space_fault` for the page:

- a page of zeros is made;
- a page of an executable is read from the file and decoded, or is in memory already;
- a page that is written while others hold it is copied. If no one else holds it, it is only made writable.

An access that the region does not allow is `SIGSEGV`, as before. A page of a program that the disk cannot read is `SIGBUS`.

**Programs in memory.** The decoded pages of an executable belong to an object, one for each file, that every process running the file shares. They stay when the last process ends. The kernel frees them, those of the program that ended the longest ago first, when it wants memory. A file cannot be opened for writing while a process runs it, nor run while it is open for writing: `ETXTBSY`. So a page read late is always of the program that started.

**Promises.** The kernel counts the pages it may come to need: all those that a process may write, its page tables, and the pages of each program that runs. `fork`, `execve`, `brk` and `pipe` fail with `ENOMEM` when the sum would pass the memory there is. Page tables are made with the region. So touching memory that was given never fails.

**What can be seen.** `sysinfo` (179) gives the memory in pages of 2187 trytes, the unit in `mem_unit`; `bufferram` counts the pages of programs that no process runs. `getrusage` (165) gives the page faults of a process, or of the children it waited for. Its other fields are 0.

## Alternatives considered

### Promise nothing, and end a process when memory runs out

More programs fit, since few use all they ask for. But a program that made no mistake may die at any instruction, and which one depends on the others. A program that gets `ENOMEM` can say so.

### `vfork` instead of copy-on-write

The child borrows the parent's memory until `execve`. It needs no faults, but the child may do almost nothing before `execve`, and a shell's subshells need a real `fork`.

### Keep the pages of programs as the file has them

The octets would be one cache for files and programs. But a tryte of a program takes two octets of its file, so a page cannot be used where it is, and each process would decode its own.

## Consequences

- A child that writes to 3 pages of a heap of 200 copies 3.
- A script of short commands runs in about half the instructions or fewer: ten `echo`s in a loop take 56% less, and an empty script 73% less.
- The first use of a part of a program costs a read from the disk, where the start paid before. A command that ends soon gains, and the first use of a feature in a long session is slower: about 20 000 instructions for a page.
- A process with a large heap may be refused a `fork` that would have worked had its child called `execve` at once. `posix_spawn`, later in M23, is for that.
- A program that is replaced while it runs must be written to a new file, then renamed over it.
