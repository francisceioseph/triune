# ADR-0113: One lock for the kernel, and a scheduler that is fair

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** the kernel of Triune OS, [os/interface.md](../../os/interface.md), the utilities `nice`, `renice` and `ps`, `tos run`

## Context

The platform has up to nine harts ([ADR-0112](0112-harts-that-take-turns.md)). The kernel was written for one. It runs with interrupts off, and gives up the hart only where it says so ([ADR-0028](0028-triune-os-kernel.md)): most of its code relies on that, and so do the buffers that its calls share. While a process waits for the disk, no other goes on in the kernel ([ADR-0087](0087-a-disk-that-takes-time.md)).

The scheduler gave each process a turn after the other. One that waits for a key had to wait for the turns of all that compute, and nobody could say that a long job matters less.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**One lock.** A hart takes it when it enters the kernel, and lets it go when it returns to a program or waits for an interrupt. So one hart at a time is in the kernel, and programs run on all of them. The lock belongs to the hart, not to the process: a process that sleeps leaves it to the next one. Harts get it in the order in which they asked, by tickets, which `LR.W` and `SC.W` give out.

**Each hart has a record**, which `tp` names while the hart is in the kernel: the process it runs, the context of its scheduler, whose real numbers its registers hold, and whether it is idle. A trap saves the `tp` of the program with its other registers.

**Harts call each other** in three cases: a process can run and a hart is idle, or runs a process that has had clearly more time; a signal comes for a process that runs elsewhere; and an entry of a page table changes, which the service `fence` of the firmware makes known to all.

**Hart 0 has the devices and the time.** The timers of the others only end turns.

**The process that has had the least time runs next.** The kernel counts for each process its *claim*, the ticks that it ran times a weight. The weight is 729 × 1.25*ⁿ* for the nice value *n*, −20 … 19, so that one step means about a tenth of a hart that two processes want: 5 steps are 25 % and 75 %. A process that slept comes back with the claim of the others less one turn. So it runs soon, and does not make up for the time that it slept. One that a signal ends goes before the others, since its end frees memory.

**`getpriority`, `setpriority` and `sched_getaffinity`** are the calls of Linux with these numbers. Only root makes a process less nice. `/dev/processes` has two more fields before the name: the nice value and the hart. The utilities `nice` and `renice` are those of POSIX, and `ps` shows `nice` and `psr`.

**`tos run` has three harts** unless `--harts` says otherwise. The tests have one, except those of this decision, and `TOS_HARTS` runs the tests of the system on as many as wanted.

## Alternatives considered

### A lock for each part of the kernel

Several harts could then be in the kernel at once, as in xv6 and in every large system. It needs an order for all locks, and a second look at every function that relies on being alone. The gain is for programs that mostly make system calls. What this machine is to show, a calculation and a window beside each other, runs in programs. The lock can be split later where measurements ask for it, as Linux and the BSDs did over the years.

### Processes that stay on one hart

A list of processes for each hart means less to agree on, but then lists must be evened out. With 32 processes one table is enough.

### Priorities that always win

The oldest rule, and still that of real-time systems: the highest priority runs, and the others wait. A program that computes at a high priority then stops all others for good, and a lock held by a low one stops the high. Shares never do that.

### Earliest eligible deadline first

Linux moved to it in 2023. It says exactly how late a process may be. It needs a request length for each process, for which programs do not ask here. The rule above is the one that Linux had from 2007 to 2023, and it is a few lines.

## Consequences

- Positive: three processes that compute take on three harts as long as one alone.
- Positive: one hart runs no code for the lock, but for two tests.
- Negative: harts that want the kernel wait for each other. A process that ends holds the lock for about 12 ms while its memory is freed.
- Negative: with one hart the order in which processes run is another than before.
- Neutral: the kernel stays not preemptive. A hart that waits for the lock runs with interrupts off.
