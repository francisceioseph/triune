# ADR-0013: Define a minimal TVM environment for programs without an OS

- **Status:** Accepted
- **Date:** 2026-12-08
- **Affects:** spec chapters 5 and 9, TVM, TAS, conformance tests

## Context

Milestone M1 builds TVM and the TAS assembler and demonstrates "Hello, world" and a recursive Fibonacci. The privileged architecture (chapter 7) and Triune OS come much later. Until then a program needs a defined starting state, a way to be loaded, and a way to print and exit. None of these were specified.

## Decision

Spec chapter 9 defines a **minimal environment**:

- **Memory map.** RAM starts at `0h1000` (= 19683) and its size is a multiple of 3⁹, by default 3¹⁵ trytes. Negative addresses and 0 … 19 682 are not backed, so null pointers trap.
- **Reset.** `pc` = the image's entry address, `sp` = the first address above RAM, every other register 0, RAM zeroed except for the image.
- **Environment calls.** `ECALL` is serviced by TVM: the service number is in **`a5`**, arguments in `a0` … `a4`, the result in `a0`, and execution continues at `pc + 3`. Services: 1 `exit`, 2 `write`, 3 `read`. Errors are negative Linux `errno` values.
- **Program images.** A line-based text format (`TRIUNE-IMAGE 1`, `entry`, `segment`, `t` and `w` lines) that TAS writes and a person can read.

The register convention was chosen by the project owner. The rest of this ADR is a proposal.

## Alternatives considered

### Service number in `a0`

More obvious to read, but it shifts every argument by one register relative to an ordinary function call, and Triune OS would probably use a different convention. With the number in the last argument register, as Linux does on RISC-V, M1 programs can keep working when the kernel takes over `ECALL`.

### Memory-mapped console instead of environment calls

A console register at a fixed address is closer to real hardware, but it needs device semantics that chapter 9 does not have yet. Environment calls need only the existing `ECALL`.

### A binary image format

Smaller and faster to load, but it needs a tool to inspect, and it would be replaced by the linked object format of milestone M2 anyway. A text image can be written by hand while TAS does not exist yet, and it shows exactly what ends up in memory.

### RAM starting at address 0

Simpler arithmetic, but address 0 would hold code, and a null-pointer dereference would read it silently.

## Consequences

- TVM can run complete programs before chapter 7 exists, and conformance tests can report pass or fail through `exit`.
- The `ECALL` services are temporary. When Triune OS defines system calls, it should keep the `a5` convention and should keep these numbers if it can.
- `write` checks that every tryte is an octet, so ternary data cannot leak to the host terminal as garbage.
- The image format is versioned (`TRIUNE-IMAGE 1`) so that it can change without ambiguity.
