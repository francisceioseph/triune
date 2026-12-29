# ADR-0121: Traces, counters and samples of processes

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** [os/interface.md §3](../../os/interface.md#traces) (`/dev/trace`, `/dev/processes`, `getrusage`); `/bin/trace`, `/bin/profile`, `/bin/ps`; `/usr/lib/names`

## Context

`tdb` ([ADR-0120](0120-a-debugger-that-goes-back.md)) sees the whole machine from outside. On Triune OS itself nothing says what a program asks of the kernel, what it costs, or where it spends its time. Unix has three tools for that: `strace`, the counters of `getrusage`, and a profiler.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**A trace is a file.** Who opens `/dev/trace` names a process with `ioctl`, and reads a record of 184 octets for each of its system calls, signals and ends, or for each sample of where it is. The processes that it makes are followed too. `poll` and pipes work as for any file, and closing the file ends the trace.

**A process follows itself or is followed.** `trace PROGRAM` makes a child, which asks to be followed and then runs the program, so nothing of the program is missed and the kernel needs no way to start a stopped process.

**No call is missed.** A trace has room for 99 records. When it is full, the process waits after its call until there is room again. Signals, samples and ends do not wait; if one finds no room, a record says how many were lost.

**A user follows only what is wholly theirs:** the real, effective and saved user must all be the caller's, and the groups be alike. When a process that a user follows runs a set-user-ID program, the trace leaves it, with a record that says so. The set-user-ID program runs with its rights, as it does without a trace. `root` may follow all.

**The kernel copies the texts that matter,** at most 48 octets of each path, and of what `read` and `write` move. The reader never sees the memory of the other process.

**Counters are always on.** Each process counts its calls, page faults, blocks, waits and lost turns. They are seven more fields in `/dev/processes`, before the name, and fill `ru_inblock`, `ru_oublock`, `ru_nvcsw` and `ru_nivcsw`.

**A sample is taken when the timer interrupts a program,** 50 times a second, with the address and the program's name. Time in the kernel counts for the function that made the call.

**Names for the samples are on the system disk.** `tos` writes `/usr/lib/names/NAME` for each program and library, a line with address and name for each function, from the maps of [ADR-0119](0119-names-and-lines-for-a-debugger.md). A program itself stays as small as before.

## Alternatives considered

### `ptrace`

It is what Unix has for this. It stops the process twice for each call and lets the other change it, which is much more to get right in the kernel. A debugger inside the system may ask for it one day; a trace does not.

### Records without waiting

The process would never be slowed down, but a trace with holes misleads.

### Files in `/proc`

[ADR-0092](0092-utilities-regex-and-processes.md) chose one device with a text for all processes; the counters follow it.

### Symbols in the executables

Every program would load or skip them, and the names are only of use to `profile`.

## Consequences

- Positive: `trace`, `profile` and `ps -o calls,minflt,inblock` answer questions that needed the host before.
- Positive: a process that nobody follows pays for the counters only: 0.3 to 0.4 percent more instructions, measured with a loop in the shell, with files, and with many small programs.
- Negative: a process that is followed runs slower, and waits while its reader does.
- Negative: programs that read `/dev/processes` by counting fields need a change, as `ps` did. The name is still last.
- Negative: a short program gets few samples. 50 a second say little about less than a second.
- Negative: the names take 253 474 octets of the system disk, 116 blocks of its 6561 without what the files themselves need.
- Negative: a program that a user builds has no names, and `profile` shows `?`.
