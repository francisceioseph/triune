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
- A slow, trit-by-trit **reference model** used as a test oracle.
- A conformance test suite derived from the specification.

### Toolchain

| Tool | Role |
|------|------|
| **TAS** | Assembler and disassembler |
| **TLD** | Linker; defines the TRIUNE object and executable format |
| **C compiler** | A backend for an existing small compiler (candidates: chibicc, LCC, QBE) implementing the BiT model |

### Triune OS

A Unix-like kernel. Expected features, in order of arrival: console I/O, processes and system calls, a simple file system, virtual memory with negative (supervisor) and positive (user) address halves, signals, pipes, and then a POSIX-compatible libc.

## Design principles

1. **Specification first.** No behavior is "whatever the emulator does".
2. **Every decision has a recorded reason.** See the [ADRs](../adr/).
3. **Ternary where it matters, binary where it must.** Native ternary everywhere inside the machine; binary compatibility through a small, explicit, inspectable boundary ([ADR-0003](../adr/0003-posix-and-binary-interop.md)).
4. **Readable over clever.** The whole stack should be something a determined student can read end to end.
