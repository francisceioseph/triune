# ADR-0120: A debugger outside the machine that goes back in time

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** new crate `tdb`; `tvm` (`System::advance`, `System::copy`), `tisa` (maps), `tos` (`kernel_of`); [spec §12.8](../../spec/12-objects-and-linking.md#128-maps)

## Context

A wrong value is found long after it was written. A debugger that only goes forward asks for a guess: stop somewhere earlier, run again, look, and guess again. Without real time, TVM repeats every run exactly, so the machine's past can be computed instead of guessed.

[ADR-0119](0119-names-and-lines-for-a-debugger.md) gave names and lines to the addresses.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**The debugger is a program of the host, `tdb`,** which has the machine inside it. It sees the firmware, the kernel and all programs with the same commands. It changes nothing in the machine: a run under `tdb` is the run without it.

**Time is counted in events:** an instruction of a hart, an interrupt that it takes, or, when all of several harts wait, a round. `System::advance(n)` runs `n` of them. However a run is divided into calls, the machine goes through the same states, and a test compares whole machines to be sure of it.

**The past is computed again** from copies of the machine. `tdb` keeps at most 16, first one for each 2 097 152 events. When there would be more, it drops every second one and doubles the distance. What was typed is kept with the event at which it came. To type in the past begins another run, and what came after is gone.

**A search backwards** runs the stretch after the last copy again, event by event, and takes the last event that fits. If there is none, it goes on with the stretch before.

**`who E` is the command that the rest is for.** It goes to just before the event that gave `E` its present value, and shows the value before and after, the source line and the calls that led there. If the instruction there does not store to that place, a device did, and `tdb` says so.

**Expressions are C, and the compiler reads them.** `tdb` puts the expression at the end of the source file that the hart is in, and walks what `tricc` makes of it. So types, macros and `static` variables mean what they mean there. An expression that would change something is refused.

**The kernel's own variables say who runs.** `tdb` reads `harts[n].thread->proc` with the same expressions, to choose the map of a program. It needs no help from the kernel and no copy of its structures.

**A disk image is read once.** What the machine writes goes to a copy in memory.

## Alternatives considered

### The remote protocol of GDB

It would bring a debugger that people know, with windows of editors. GDB knows neither words of 27 trits nor this instruction set, so it would first need a port, in another repository.

### A debugger on Triune OS, with `ptrace`

It is what Unix has, and could come later for programs. It cannot see the kernel, and cannot go back.

### A record of every write

Going back would take no time. A second of the machine writes hundreds of thousands of words, and a copy with a second run needs no record.

### Undo each instruction

Many instructions lose what they overwrite, so each would need a record too.

## Consequences

- Positive: a wrong value is followed to its cause without a guess, in the kernel too. [Tutorial 4](../tutorial/04-find-a-bug-backwards.md) does it.
- Positive: a failure that was seen once can be looked at any number of times.
- Negative: looking at each event takes about 18 million of them a second, against more than 100 million without. A search over 100 million events takes some six seconds.
- Negative: a run in real time, such as one of `tos run`, cannot be repeated from what is kept today.
- Negative: local variables have no names (ADR-0119), and expressions of TObjC are not understood. Its programs can be stepped by lines.
- Negative: `tdb` depends on names in the kernel: `harts`, `usertrap` and the members that lead to a process.
