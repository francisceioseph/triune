# System Overview

> **Informative.** How the parts of TRIUNE fit together. The normative definitions are in [`spec/`](../../spec/).

## The stack

```
┌─────────────────────────────────────────────────────────┐
│  Programs: sh and the utilities (TObjC), C programs      │
├─────────────────────────────────────────────────────────┤
│  System (TObjC) · Foundation · libtobjc · libc (Tri-C)   │
├─────────────────────────────────────────────────────────┤
│  Triune OS kernel                                        │
│  processes · signals · virtual memory · files · clocks   │
├─────────────────────────────────────────────────────────┤
│  Firmware: the services of the full platform, in M       │
├─────────────────────────────────────────────────────────┤
│  TISA: the architecture contract                         │
│  base ISA · extensions "B" and "F" · privileged part     │
├─────────────────────────────────────────────────────────┤
│  TVM: the virtual machine         (or, someday, silicon) │
│  hart · RAM · console · timer · disk · real-time clock   │
├─────────────────────────────────────────────────────────┤
│  Host: Linux / macOS / Windows on binary hardware        │
└─────────────────────────────────────────────────────────┘

  On the host: TAS · TLD · tricc · tobjc · tos, which builds and runs it all
```

## Components

### TISA: the specification

The contract between hardware and software: data types, registers, encodings, instruction semantics, privilege levels, traps and virtual memory. Everything else in TRIUNE is built against TISA, never against TVM's internals. That is what makes a future hardware implementation, or a second emulator, possible.

### TVM: the virtual machine

A software implementation of TISA and of two platforms ([spec/09](../../spec/09-platform.md)): a minimal environment for bare programs, and the full platform, with firmware in mode M, a console, a timer, a power controller, an interrupt controller, a disk and a real-time clock. Design notes:

- Values held as host integers for speed ([ADR-0004](../adr/0004-emulator-value-representation.md)).
- `TIME` counts instructions, at a nominal million a second, so that every run repeats exactly; the clock's epoch comes from the host or from a test ([ADR-0044](../adr/0044-clock-and-time.md)).
- `--trace` prints each instruction as it runs.
- A slow, trit-by-trit **reference model** used as a test oracle ([tref](../../tref/README.md)).
- A [conformance test suite](../../conformance/README.md) derived from the specification.

### Toolchain

| Tool | Role |
|------|------|
| **TAS** | Assembler and disassembler |
| **TLD** | Linker: combines TRIUNE objects into program images, and leaves out the sections a program cannot reach ([spec/12](../../spec/12-objects-and-linking.md), [ADR-0040](../adr/0040-sections-collection-and-method-pruning.md), [tld/](../../tld/README.md)) |
| **`tdb`** | Debugger: runs the whole machine inside it, and goes back in its time ([ADR-0120](../adr/0120-a-debugger-that-goes-back.md), [tdb/](../../tdb/README.md)) |
| **tricc** | The Tri-C compiler, written in Rust, implementing the BiT model and the C ABI of [spec/11](../../spec/11-c-abi.md) ([ADR-0018](../adr/0018-tricc-compiler.md), [ADR-0022](../adr/0022-tricc-design.md), [tricc/](../../tricc/README.md)) |
| **tobjc** | The compiler of Triune Objective-C to Tri-C, and its runtime `libtobjc` ([tobjc/language.md](../../tobjc/language.md), [ADR-0030](../adr/0030-triune-objective-c.md)) |
| **tos** | Builds the kernel, the programs and the disk image, and boots them on TVM with `tos run` ([os/README.md](../../os/README.md)) |

### Triune OS

A Unix-like system ([os/README.md](../../os/README.md)), whose interface is normative in [os/interface.md](../../os/interface.md) and follows Linux's system calls:

- **Kernel**, in Tri-C: processes with `fork` and `exec`, virtual memory with the kernel in the negative half and programs in the positive one, a file system of words, pipes, signals and process groups, and clocks.
- **C library**, in Tri-C: the POSIX interfaces that [os/posix.md](../../os/posix.md) lists, with the environment, `<time.h>` and `<signal.h>`.
- **Userland**, in TObjC over the system layer `System`: the shell, with variables, globbing and control flow ([os/sh.md](../../os/sh.md)), and some thirty utilities.

The libraries are shared: `/lib` holds `libc`, `libtobjc`, `libkit` and `libtisa`, each at an address of its own, and every process that uses one uses the same pages ([ADR-0083](../adr/0083-shared-libraries.md)). Of its own code a program carries only what it reaches: the linker drops unreachable sections, and TObjC classes keep only the methods whose selectors are named.

## Design principles

1. **Specification first.** No behavior is "whatever the emulator does".
2. **Every decision has a recorded reason.** See the [ADRs](../adr/).
3. **Ternary where it matters, binary where it must.** Native ternary everywhere inside the machine; binary compatibility through a small, explicit, inspectable boundary ([ADR-0003](../adr/0003-posix-and-binary-interop.md)).
4. **Readable over clever.** The whole stack should be something a determined student can read end to end.

## Design lineage

TISA is a **RISC** (reduced instruction set computer) architecture. It follows the line that runs from Berkeley RISC and Stanford MIPS in the early 1980s to RISC-V today, and RISC-V is its closest relative. The spec does not borrow RISC-V's definitions, but several ADRs compare their choices with RISC-V's.

### What TISA shares with RISC

| Trait | In TISA |
|-------|---------|
| Fixed-length instructions | Every instruction is one 27-trit word ([§4.1](../../spec/04-instruction-encoding.md#41-principles)) |
| Load/store architecture | Only `LT`, `LW`, `ST` and `SW` access memory; all other instructions work on registers ([§5.7](../../spec/05-base-instructions.md#57-loads-and-stores)) |
| One addressing mode | Base register plus a signed immediate offset |
| A large register file | 27 general-purpose registers, with `r0` hardwired to zero ([§2.1](../../spec/02-programmer-model.md#21-general-purpose-registers)) |
| Few, regular formats | R, I, S, U, J and B3, with register fields in fixed positions ([§4.3](../../spec/04-instruction-encoding.md#43-formats)) |
| No condition flags | `CMP` writes its result to a register ([§2.4](../../spec/02-programmer-model.md#24-no-condition-flags)) |
| A small base set | 32 instructions ([§5.2](../../spec/05-base-instructions.md#52-opcode-map)) |
| Constants in two steps | `LUI` then `ADDI` builds any word constant ([§4.5](../../spec/04-instruction-encoding.md#45-building-constants)) |

### Where TISA departs from RISC-V

Each departure keeps the RISC rule of one simple operation per instruction. Most of them come from balanced ternary itself.

| Topic | RISC-V | TISA | Why |
|-------|--------|------|-----|
| Conditional branches | Two-way branches (`BEQ`, `BNE`, `BLT`, `BGE` and unsigned variants) | One three-way branch, `B3`, with a target for less, equal and greater ([§4.4](../../spec/04-instruction-encoding.md#44-the-three-way-branch)) | A comparison in balanced ternary naturally yields one of three trit values |
| Signed and unsigned | Separate unsigned compares, branches and shifts | None: there is only one kind of integer | Balanced ternary has no sign bit and no separate unsigned interpretation |
| Building constants | The upper part needs a +1 correction when the lower part is negative | No correction ever needed | Every trit field is already signed ([§4.5](../../spec/04-instruction-encoding.md#45-building-constants)) |
| Shifts | Separate left, logical-right and arithmetic-right shifts | One `SH` with a signed amount ([ADR-0007](../adr/0007-signed-shift-amount.md)) | A right shift in balanced ternary is already signed and rounds to nearest |
| Division | Truncation only; division by zero returns a defined value | Truncate, nearest or floor, chosen by one trit; division by zero traps ([ADR-0006](../adr/0006-division-rounding-modes.md)) | Truncation matches C, floor matches Python and similar languages, and nearest is what discarding low trits does |
| Logic | `AND`, `OR`, `XOR`, and `NOT` as a pseudo-instruction | `TMIN`, `TMAX`, `TMUL`, `TSUM`, `TCONS`; inversion is negation ([§5.5](../../spec/05-base-instructions.md#55-tritwise-logic)) | Ternary logic has different primitive operators ([foundations](../foundations/02-ternary-logic.md)) |
| Opcode layout | Shared major opcodes with function fields | A symmetric map: negating the class digit gives the immediate or store form ([ADR-0005](../adr/0005-opcode-map-and-strict-decoding.md)) | Uses the symmetry of balanced digits; keeps decoding simple |
| Unassigned encodings | Reserved; some are left to implementations | Always trap ([§5.1](../../spec/05-base-instructions.md#strict-decoding)) | No behavior is "whatever the emulator does" |

> **Note.** RISC-V is compared here because it is well documented and widely taught, which makes it a useful reference for students. TISA is not compatible with RISC-V, and nothing in TISA depends on it.
