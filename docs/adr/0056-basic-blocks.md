# ADR-0056: Run decoded basic blocks in TVM, and keep the single step as the definition

- **Status:** Proposed
- **Date:** 2026-12-18
- **Affects:** TVM (does not affect the specification)

## Context

After a first round of work on its interpreter, TVM ran Triune OS at about 41 million instructions a second ([tvm/README.md](../../tvm/README.md#speed)). For each instruction it still translated `pc`, read the word, looked for its decoded form, and asked whether an interrupt was due. QEMU and other emulators do this work once for each **basic block**: a run of instructions with one entry, ending at a jump.

In a shell session on Triune OS a block has 5.5 instructions on average, and 6 million instructions start at fewer than 6 000 different places. So blocks are worth keeping.

Two rules limit the design. No program may see a difference. And outside the real-time mode a run must repeat exactly: `TIME` counts instructions, and each interrupt arrives at the same instruction as before ([spec §9.8](../../spec/09-platform.md#timer)).

TISA also has no instruction that announces new code, such as RISC-V's `FENCE.I`. By [spec §3.4](../../spec/03-memory-model.md#34-ordering) the next fetch sees a store.

## Decision

### One definition of an instruction

`Hart::step` stays as it was and remains the only full definition of an instruction in TVM. A block executes only what registers and RAM decide. At anything else it stops **before** the instruction, having changed nothing of it, and `step` executes it:

- a CSR access, `ECALL`, `EBREAK`, `MRET`, `SRET`, `WFI`, `SFENCE.VMA`, `LR.W`, `SC.W`, or a word that does not decode: these are never in a block;
- an instruction that would trap: a page fault, a misaligned or unbacked address, a division by zero, a value that is not an octet;
- a load or store that reaches a device.

Values come from `tisa::semantics` in both paths.

### Blocks

- A block starts at a physical address and ends after a jump, before an instruction that cannot be in one, or at the end of its **granule**: 243 = 3⁵ trytes, a ninth of a page. It never crosses a page, so one translation serves it.
- The hart keeps blocks in a direct-mapped table of 16 384 entries, by physical address. Address spaces that share a page share its blocks, and a change of `satp` or of mode invalidates nothing.

### Code that changes

- `Ram` keeps a version for each granule. Decoding a block marks its granule; the first write to a marked granule changes its version. A block runs only if its version is still the granule's.
- Every write goes through `Ram`, so stores, the disk and program loading are all covered. The blitter takes the whole of RAM to write in, so a list that draws changes every version.
- A store that changes marked code ends the running block after that store.

### Interrupts and time

- `System::run` first asks how many instructions are certain to need no interrupt and no look at a device: up to the tick where `TIME` reaches `TIMECMP`, and up to the next poll of the host, at most 255. Blocks run within that number and are cut short by it.
- They do not run while an interrupt is due, or while a device may have changed since the platform last looked.
- `TIME`, `cycle` and `instret` advance by the number executed when the blocks stop. Nothing in a block can read them.

### Tests

- `tvm/tests/blocks.rs` runs random programs, with interrupts, traps, devices, translation and stores into their own code, with `run` and with `step`, and compares the whole machine at random points.
- `conformance/platform/code.s` changes code by a store, a disk read, a blitter copy and a page table.
- The conformance suite, in lockstep with `tref`, also ends in the same state under `run`. So does a session of Triune OS.

## Alternatives considered

### Blocks that handle traps and devices themselves

Blocks would stop less often. But 99% of the instructions of a shell session already run in blocks, and every trap would then be defined twice.

### Invalidate with a list of blocks for each page

A write would find the blocks of its page and remove them. The versions need no list, cost one comparison for each block, and put all the work where it is rare.

### One version for each page

Simpler, but the page where the kernel's code ends and its data begins would lose its blocks at every store to that data.

### Blocks by virtual address

QEMU adds such a table in front of the physical one. TVM remembers instead the page that the last block was in, which removes the translation within a page without new rules for `satp`, `SFENCE.VMA` and modes.

### A just-in-time compiler

It would run faster still, but needs `unsafe` code, memory that is both written and executed, and a back end for each host. It is left for a decision of its own, [ADR-0057](0057-jit-compiler.md).

## Consequences

- TVM runs Triune OS at about 120 to 130 million instructions a second: three times the speed before blocks and 17 to 18 times that before any work on speed.
- Every new instruction must be added to `step`. Adding it to blocks is optional, and only for speed.
- A device that writes RAM must do so through `Ram`. One that takes the whole of RAM to write in is correct, but makes every block be decoded again when next used. The blitter could name the rows it draws instead.
- Software that changes a page-table entry without `SFENCE.VMA` may see the change at a different instruction than before. [Spec §8.10](../../spec/08-virtual-memory.md#810-sfencevma) promises it no moment.
- A program that stores into the granule it runs from decodes it again after each such store, and runs slowly.
- The versions take 8 octets for each 243 trytes of RAM: 461 KiB for the default size.
