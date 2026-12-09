# System Overview

> **Informative.** How the parts of TRIUNE fit together. The normative definitions are in [`spec/`](../../spec/).

## The stack

```
┌─────────────────────────────────────────────────────────┐
│  User programs (C, assembly)         sh, coreutils, …    │
├─────────────────────────────────────────────────────────┤
│  libc (POSIX API, BiT model)                             │
├─────────────────────────────────────────────────────────┤
│  Triune OS kernel                                        │
│  processes · virtual memory · file system · drivers      │
├─────────────────────────────────────────────────────────┤
│  TISA: the architecture contract                         │
│  base ISA · extension "B" · privileged architecture      │
├─────────────────────────────────────────────────────────┤
│  TVM: the virtual machine         (or, someday, silicon) │
│  CPU core · memory · console · timer · disk · network    │
├─────────────────────────────────────────────────────────┤
│  Host: Linux / macOS / Windows on binary hardware        │
└─────────────────────────────────────────────────────────┘

  Toolchain (runs on the host): TAS assembler · linker · C compiler
```

## Components

### TISA: the specification

The contract between hardware and software: data types, registers, encodings, instruction semantics, privilege levels, traps and virtual memory. Everything else in TRIUNE is built against TISA, never against TVM's internals. That is what makes a future hardware implementation, or a second emulator, possible.

### TVM: the virtual machine

A software implementation of TISA plus a minimal **platform**: memory-mapped console, timer, block device and, later, network. Design notes:

- Values held as host integers for speed ([ADR-0004](../adr/0004-emulator-value-representation.md)).
- A built-in debugger: single-step, breakpoints, register and memory dumps in `0t` / `0h` notation.
- A slow, trit-by-trit **reference model** used as a test oracle ([tref](../../tref/README.md)).
- A [conformance test suite](../../conformance/README.md) derived from the specification.

### Toolchain

| Tool | Role |
|------|------|
| **TAS** | Assembler and disassembler |
| **TLD** | Linker: combines TRIUNE objects into program images ([spec/12](../../spec/12-objects-and-linking.md), [tld/](../../tld/README.md)) |
| **tricc** | The Tri-C compiler, written in Rust, implementing the BiT model and the C ABI of [spec/11](../../spec/11-c-abi.md) ([ADR-0018](../adr/0018-tricc-compiler.md), [ADR-0022](../adr/0022-tricc-design.md), [tricc/](../../tricc/README.md)) |

### Triune OS

A Unix-like kernel. Expected features, in order of arrival: console I/O, processes and system calls, a simple file system, virtual memory with negative (supervisor) and positive (user) address halves, signals, pipes, and then a POSIX-compatible libc.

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
