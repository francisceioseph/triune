# ADR-0087: Let the disk take time, and one process hold the kernel meanwhile

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** [spec §9.8](../../spec/09-platform.md#disk), `tvm/`, `os/kernel/`, conformance tests

## Context

A disk transfer may finish at any time after its command, and raises an interrupt ([ADR-0026](0026-interrupt-controller-and-disk.md)). TVM has finished each before the next instruction, and the kernel reads `STATUS` until it changes ([ADR-0029](0029-triune-os-file-system.md)). On a machine whose disk takes time, everything would stop at each block. Milestone M24 asks that other programs run meanwhile.

Sleeping in the middle of a call is the difficult part. The kernel counts on running without interruption from one `sleep` to the next: buffers, inodes, the open transaction, the static buffers for paths, and the tables of pages all change in several steps. Any copy to or from a program can also read the disk, as its page may not be there yet ([ADR-0080](0080-pages-when-touched.md)).

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

### The specification

- A command is ignored while a transfer goes on, as it already is while `STATUS` is not 0.
- An accepted command keeps the `BLOCK` and the `ADDRESS` that it was given.
- Software leaves the page alone until the transfer ends.

### TVM

`--disk-latency N` makes each transfer take *N* ticks. The default is 0, as before. The block moves at the end, all at once. `tos run` takes 100 ticks, 100 µs on its clock, which is about what an SSD takes.

### The kernel

**While a process waits for the disk, only that process goes on in the kernel.** The others run their programs. One that makes a call, faults, or was asleep in the middle of a call and wakes, waits until the process with the transfer leaves the kernel or sleeps for something else, such as a pipe.

- `disk_rw` starts the transfer, names the current process in `disk_waiter`, and sleeps until the interrupt. If `STATUS` has changed already it does not sleep.
- A process that gives up the processor is marked `in_kernel`, unless it is on its way back to its program. The scheduler passes over those while there is a `disk_waiter`.
- A process whose transfer has ended runs first, and the interrupt of the disk ends the turn of the one that runs.
- A process that held others back gives them their turn when its call ends, and the scheduler goes on after it. Otherwise one that reads all the time would keep the kernel for itself.
- When the machine starts, and when it commits the journal with nothing to run, no process can sleep: the kernel reads `STATUS` until it changes.

Interrupt handlers run also while a process waits. They only wake processes, and change what no call relies on across a copy to or from its program.

## Alternatives considered

### Locks on each buffer and inode, as in xv6

Calls on different files would go on at the same time, and one that needs no file would never wait. Every path through the file system, the mapped files and the page faults would need an order of locks, and every copy to or from a program would become a place where the rest of the kernel changes. The gain is small here: there is one disk, which moves one block at a time, and one hart. This is worth another look with threads (M29).

### A lock around the file system only

Calls such as `read` on a pipe could go on during a transfer. But they copy to programs, which can fault and need the file system. So each of them would have to be right with others running in the middle of a copy. Today only the interrupt handlers have to be.

### Keep polling

The kernel stays as it is. On a disk of 100 µs, the machine does nothing else for the time of each transfer.

## Consequences

- A program that computes goes on while another reads the disk. A program that needs the kernel waits for the call that reads, at most.
- That wait can be as long as the other call, which for a large `write` is many blocks. A key typed meanwhile is taken by the interrupt, and reaches its program after that.
- Without latency nothing sleeps for the disk, and the paths of before are used. The tests of `os/tests/posix.rs` and `os/tests/journal.rs` run with latency, and the others without.
