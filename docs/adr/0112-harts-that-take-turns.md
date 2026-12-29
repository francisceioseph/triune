# ADR-0112: Give the platform up to nine harts, which TVM runs in turns

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** [spec §7.6](../../spec/07-privileged.md#76-interrupts), [§8.11](../../spec/08-virtual-memory.md#811-atomic-access), [§9.6 to §9.10](../../spec/09-platform.md#96-the-full-platform), TVM, the firmware

## Context

Milestone [M29](../architecture/roadmap.md#m29-more-than-one-hart) gives Triune OS threads and more than one hart. The architecture allows several harts since chapter 2, orders their memory accesses in the simplest way ([§3.4](../../spec/03-memory-model.md#34-ordering)), and has `LR.W` and `SC.W`. The platform has one hart: there is no way to start another, to interrupt it, or to give it a timer.

Two properties of TVM must stay. A run without real time repeats exactly, which every test and the debugger of [M31](../architecture/roadmap.md#m31-seeing-inside) need. And a machine with one hart runs exactly as before.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**The platform has 1 to 9 harts.** All start in the firmware at reset, each with its number in `a0` and in `mhartid`.

**Each hart has a timer of its own.** `TIMECMP` of hart *n* is at offset 3 + 3*n* of the timer. `TIME` is one for all.

**A hart interrupts another by a register.** The interrupt controller gets `HARTS`, how many there are, at offset 6, and `CALL` of hart *n* at offset 9 + 3*n*. While `CALL` is 1, the M software interrupt of that hart is pending.

**The devices interrupt hart 0 only.** It passes on what others must do.

**The firmware gets four services:** `harts`, `start_hart`, `call_hart`, which raises the S software interrupt of another hart, and `fence`, which returns after every hart that runs has executed `SFENCE.VMA`. The last one works even if a hart has its S interrupts off.

**TVM runs the harts in rounds.** In a round each hart, from 0 up, executes up to 3⁵ = 243 instructions. A hart that waits in `WFI` ends its turn, and is passed over until an interrupt is ready. `TIME` stands still during a round, and then moves by as many ticks as the hart that executed most did. All of it depends on the program and its input alone, so a run repeats exactly.

**A reservation may end for no visible reason.** An implementation may end it at any time, if a loop as that of §8.11 still succeeds. TVM ends it when a turn begins.

## Alternatives considered

### A thread of the host for each hart

It would be faster on a host with several processors. But no two runs would be the same, and every access to memory would have to be atomic on the host. The machine is for teaching: a race that shows once in a thousand runs teaches less than one that can be run again.

### One instruction from each hart at a time

It is as deterministic, and shows more ways in which harts can meet. It makes the blocks of [ADR-0056](0056-basic-blocks.md) useless, and so the machine many times slower. The order between harts that a round gives is one of those that sequential consistency allows.

### Let each hart see `TIME` move in its turn

Then hart 1 would begin its turn at a time that hart 0 has passed, and time would go back from one to the other.

### Deliver each source to any hart that enables it

RISC-V's controller does. With one lock in the kernel ([M29](../architecture/roadmap.md#m29-more-than-one-hart)), a second hart that enters it for a device would only wait.

## Consequences

- Positive: locks, races and idle harts can be taught on a machine where each run can be repeated.
- Positive: one hart costs what it did, and its runs are the same instruction by instruction.
- Negative: more harts do not make the machine do more in a second of the host. They do more in a second of the guest.
- Negative: `TIME` is coarser with several harts, up to 243 µs.
- Negative: a kernel that never starts the others leaves them in the firmware, waiting.
