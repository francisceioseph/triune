# ADR-0026: Add an interrupt controller, console interrupts and a disk with DMA to the full platform

- **Status:** Accepted; what a command does while a transfer goes on, and TVM's latency, settled by [ADR-0087](0087-a-disk-that-takes-time.md)
- **Date:** 2026-12-09
- **Affects:** spec chapters 7 and 9, TVM, conformance tests

## Context

Milestone M4 boots Triune OS to a shell prompt ([roadmap](../architecture/roadmap.md#m4-triune-os)). The full platform of [ADR-0025](0025-full-platform-and-firmware.md) has a console, a timer and a power controller. Two things a kernel needs are missing:

- **Device interrupts.** Only the timer interrupts. A kernel that waits for a key has to poll `RX`, so it cannot let other processes run while it waits. ADR-0025 and [ADR-0023](0023-privileged-architecture.md) left the interrupt controller for M4, and [spec §9.11](../../spec/09-platform.md#911-open-questions) listed it as an open question.
- **Storage.** A file system needs a block device. ADR-0025 also left that for M4.

Chapter 7 already has the interrupt that both need: *S external* (interrupt 5, `xcause` −5). Nothing on the platform raises it yet. Trit 5 of `mip` is today a trit that only software in M writes ([§7.6](../../spec/07-privileged.md#76-interrupts)).

The project owner chose to start phase 1 of the M4 plan with the recommended direction: one interrupt controller that drives S external directly, an interrupt from console input, and a disk that moves whole blocks to and from RAM. This ADR proposes the details.

## Decision

### Memory map

Two new device pages join the three of ADR-0025.

| Physical addresses | Contents |
|--------------------|----------|
| `0hZC00` (= −10935) … −8 749 | disk, page −5 |
| `0hM00` (= −8748) … −6 562 | interrupt controller, page −4 |

The rules of §9.8 for device registers apply unchanged: every register is a word, only `LW`, `SW`, `LR.W` and `SC.W` reach it, and reading has no side effect.

### Interrupt sources

A **source** is a device condition that can interrupt. Each source has a number *n* from 1 to 26, which is also its trit in the controller's registers. Trit 0 is never a source.

| *n* | Source | Pending while |
|----:|--------|---------------|
| 1 | console input | `RX` shows an octet or the end of input |
| 2 | disk | `STATUS` is not 0 |

A source is **level-triggered**: it is pending exactly while its condition holds. Software clears it by changing the device, never by writing the controller.

### Interrupt controller

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `PENDING` | trit *n* is 1 when source *n* is pending, 0 otherwise | ignored |
| 3 | `ENABLE` | the enabled sources: trit *n* is 0 or 1 | trit *n* becomes 1 if the written trit *n* is 1 and *n* is a source, else 0 |

The controller's output is 1 when some source is both pending and enabled. At reset `ENABLE` is 0.

The output drives **S external** directly. Chapter 7 changes in one place: trit 5 of `mip` reads 1 when software in M has written 1 to it **or** the platform holds it at 1. A write by software in M changes only the software trit. `sip` shows the same value. The platform never sets M external (trit 6).

### Console input interrupt

The console becomes source 1. Nothing else about it changes. Input that has not arrived yet is not pending. A host that cannot tell whether input has arrived without waiting MAY treat it as arrived, and wait when `RX` is read, as before.

TVM reads standard input on a separate host thread, so that a kernel sees input as it arrives and can run other processes meanwhile. Input given as a byte string, as in the tests, has always arrived, so every run repeats exactly.

### Disk

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `BLOCK` | the block number | sets it |
| 3 | `ADDRESS` | the physical address of the buffer | sets it |
| 6 | `COMMAND` | 0 | 1 reads block `BLOCK` into RAM at `ADDRESS`; −1 writes RAM at `ADDRESS` to block `BLOCK`; other values are ignored |
| 9 | `STATUS` | 0 idle, 1 done, −1 failed | any value sets it to 0 |
| 12 | `COUNT` | the number of blocks | ignored |

- A **block** is 3⁷ = 2187 trytes, one page ([§8.2](../../spec/08-virtual-memory.md#82-pages)). Blocks are numbered 0 to `COUNT` − 1.
- A command is accepted only while `STATUS` is 0; otherwise it is ignored.
- A command **fails**, with `STATUS` −1 and no memory or block changed, if `BLOCK` is not in 0 … `COUNT` − 1, if `ADDRESS` is not a multiple of 2187, or if the 2187 trytes from `ADDRESS` are not all RAM.
- An accepted command that does not fail moves the whole block and then sets `STATUS` to 1. It reads or writes physical memory: no translation and no permission check apply.
- The transfer MAY finish at any time after the command. Software MUST wait for `STATUS` to change, by polling it or with the interrupt. On TVM it finishes before the next instruction.
- A transfer into RAM ends the hart's reservation ([§8.11](../../spec/08-virtual-memory.md#811-atomic-access)).
- A platform with no disk shows `COUNT` = 0, so every command fails.

The direction of a transfer is the sign of the command, so that 1 and −1 mirror each other as a load and a store do.

### Disk images

TVM keeps a disk in a host file, given with `tvm --disk FILE`. Each tryte takes 2 octets, a little-endian two's-complement integer in −9841 … 9841, so a block takes 4374 = `0h600` octets. A file's length MUST be a multiple of 4374. A block that holds an octet pair outside that range cannot be read: the command fails. Writes go to the file at once.

## Alternatives considered

### A controller with priorities and claim/complete, as in the RISC-V PLIC

The PLIC gives each source a priority and makes software claim and complete an interrupt. That suits many harts sharing many devices. With one hart and two sources it adds registers that teach little. Claiming is also a read with a side effect, which §9.8 forbids. Level-triggered sources and a pending mask let a kernel do the same work with one `LW`.

### Route the controller to M external and let the firmware forward it

The firmware forwards the M timer to S this way ([§9.10](../../spec/09-platform.md#910-firmware)). Doing the same for devices would put the firmware on every interrupt path and need a service to acknowledge it. RISC-V lets the PLIC raise S external directly for the same reason.

### Edge-triggered sources

An edge-triggered source fires once per event and must be remembered by the controller. Level-triggered sources cannot lose an event: a kernel that has not yet serviced a device sees it pending again.

### Programmed I/O through a data register

A data register that the kernel reads 2187 times per block is simpler to build, but slower, and it hides what a real disk controller does. Moving a whole page with one command shows DMA, and makes the block cache of a kernel line up with its pages.

### Blocks of 512 or 4096 octets

Common binary sizes. A block of one page keeps every buffer page-aligned and lets a kernel map a cached block straight into an address space. Octet-oriented data still fits: in the Binary-in-Ternary model ([ADR-0003](0003-posix-and-binary-interop.md)) a page holds 2187 octets, one per tryte.

### A disk that finishes after a delay

Finishing after a fixed number of ticks would force kernels to handle the interrupt. But the spec already lets the transfer finish at any time, and conformance tests are simpler when TVM finishes at once. A later TVM MAY add a delay without changing the specification.

## Consequences

- A kernel can sleep with `WFI` until a key arrives or a block is read, and run other processes in the meantime.
- A kernel can store a file system on the disk, which phase 4 of M4 needs. A tool to build disk images comes with that phase; until then a file of zeros of the right length, such as one made with `truncate`, is an empty disk.
- Trit 5 of `mip` has two writers, software in M and the platform. A kernel that reads `sip` cannot tell them apart, as in RISC-V.
- TVM gains a host thread for interactive input. The thread reads ahead of the kernel, so input typed after the machine stops is lost, as with any terminal program.
- The firmware needs no change: it already delegates S external to S.
- `COMMAND` ignored while `STATUS` is not 0 means a kernel must acknowledge each transfer before the next one. That is one `SW` per block.
