# ADR-0023: Define three privilege modes, control registers and traps on the RISC-V model, with ternary fields

- **Status:** Accepted
- **Date:** 2026-12-09
- **Affects:** spec chapters 2, 5, 7 and 9, TVM, TAS, conformance tests

## Context

Milestone M3 adds the privileged architecture ([roadmap](../architecture/roadmap.md#m3-privileged-architecture)). Its demo is a bare-metal monitor that takes timer interrupts and runs a user-mode program in its own address space. Chapter 7 must come first: modes, control registers, traps and interrupts. Virtual memory (chapter 8) and the platform's devices and boot (chapter 9) build on it.

Today an exception stops the machine ([§5.10](../../spec/05-base-instructions.md#510-exceptions)), and the minimal environment of chapter 9 services `ECALL` itself ([ADR-0013](0013-minimal-tvm-environment.md)). Every TVM test, the conformance suite and the `tricc` runtime depend on that environment.

The project owner settled the main choices in a round of questions:

- three modes, U, S and M, as in RISC-V;
- control registers in a CSR address space, with atomic read-and-write instructions, the minimum mode coded in the register number;
- one trap vector per mode and a cause register;
- delegation of traps from M to S, per cause;
- the minimal environment stays, next to the full platform of chapter 9;
- the timer is a memory-mapped device of chapter 9, and pending and enabled interrupts are CSRs.

This ADR records those choices and proposes the details below them: register numbers, field layouts, cause codes, opcodes, and how the minimal environment delivers traps.

## Decision

### Modes

- A hart is always in one of three **privilege modes**, held as one trit: **U** (user) = −1, **S** (supervisor) = 0, **M** (machine) = +1. A larger trit is a more privileged mode, so modes compare as integers.
- Reset puts the hart in M.

### Control and status registers (CSRs)

- A CSR is named by a **9-trit number** (−9 841 … +9 841). The number is written as three heptavintimal digits.
- Trit t8 of the number is the **lowest mode** that may access the register (T = U, 0 = S, 1 = M). Trit t7 is the **access**: 0 = read-write, 1 = read-only; T is reserved. Trit t6 is 0 in every register this ADR assigns. Trits t0–t5 are the index.
- Accessing a CSR from a less privileged mode, or writing a read-only CSR, raises *illegal-instruction*. So does any number not assigned.
- Assigned registers:

| Number | Name | Number | Name | Meaning |
|--------|------|--------|------|---------|
| `0h001` (= 1) | `sstatus` | `0h901` (= 6562) | `mstatus` | status: interrupt enables, previous mode |
| | | `0h902` (= 6563) | `medeleg` | exceptions delegated to S |
| | | `0h903` (= 6564) | `mideleg` | interrupts delegated to S |
| `0h004` (= 4) | `sie` | `0h904` (= 6565) | `mie` | interrupts enabled |
| `0h005` (= 5) | `stvec` | `0h905` (= 6566) | `mtvec` | trap vector |
| `0h011` (= 28) | `sscratch` | `0h911` (= 6589) | `mscratch` | a word for the trap handler |
| `0h012` (= 29) | `sepc` | `0h912` (= 6590) | `mepc` | address of the interrupted instruction |
| `0h013` (= 30) | `scause` | `0h913` (= 6591) | `mcause` | why the trap happened |
| `0h014` (= 31) | `stval` | `0h914` (= 6592) | `mtval` | address or instruction word of the trap |
| `0h015` (= 32) | `sip` | `0h915` (= 6593) | `mip` | interrupts pending |
| | | `0hC01` (= 8749) | `mhartid` | this hart's number, read-only |
| `0hU01` (= −4373) | `cycle` | | | cycles, read-only, readable in U |
| `0hU02` (= −4372) | `instret` | | | instructions retired, read-only, readable in U |

- Every field of a CSR is one trit or a word. **A write of a value that a field cannot hold stores 0 in that field.** Trits that no field uses read 0 and ignore writes.
- `sstatus`, `sie` and `sip` are views of `mstatus`, `mie` and `mip` that show only the fields S may see.

### Fields

- **`mstatus`:** t0 = `SIE`, t1 = `MIE` (interrupt enables, 0 or 1); t3 = `SPIE`, t4 = `MPIE` (enables before the trap); t6 = `SPP` (mode before a trap to S: T or 0); t7 = `MPP` (mode before a trap to M: T, 0 or 1). `sstatus` shows `SIE`, `SPIE` and `SPP`.
- **`mie`, `mip`, `mideleg`:** trit *n* belongs to interrupt *n*, each 0 or 1.
- **`medeleg`:** trit *k* delegates exception code *k*, 0 or 1. Code 11 (*environment-call* from M) cannot be delegated.
- **`xtvec`:** a word-aligned handler address plus a mode in trit t0, which is always 0 in a multiple of 3. Mode 0 = **direct**: every trap goes to the address. Mode 1 = **vectored**: interrupt *n* goes to the address + 3*n*. T is reserved and stores 0.
- **`xepc`:** trit t0 always reads 0.
- **`cycle`, `instret`:** counters that wrap at 27 trits. `cycle` also counts an instruction that raises an exception; that is the only state such an instruction changes.

### Causes

- **`xcause` is positive for an exception and negative for an interrupt.** 0 never happens.
- Exceptions:

| Code | Exception | `xtval` |
|-----:|-----------|---------|
| 1 | *instruction-address-misaligned* | the target |
| 2 | *instruction-access-fault* | the address |
| 3 | *illegal-instruction* | the instruction word |
| 4 | *breakpoint* | 0 |
| 5 | *load-address-misaligned* | the address |
| 6 | *load-access-fault* | the address |
| 7 | *store-address-misaligned* | the address |
| 8 | *store-access-fault* | the address |
| 9 | *environment-call* from U | 0 |
| 10 | *environment-call* from S | 0 |
| 11 | *environment-call* from M | 0 |
| 12 | *integer-divide-by-zero* | 0 |
| 13 | *invalid-octet* (extension "B") | the address |

  Codes 14 to 16 are kept for the page faults of chapter 8.
- Interrupts, where *n* gives `xcause` = −*n*: 1 S software, 2 M software, 3 S timer, 4 M timer, 5 S external, 6 M external. When several are ready, the order is 6, 2, 4, 5, 1, 3.

### Taking a trap

- An exception in mode *p* goes to S if *p* ≤ S and its `medeleg` trit is 1; otherwise to M. An interrupt goes to S if its `mideleg` trit is 1, and otherwise to M.
- An interrupt is **ready** when its `mip` and `mie` trits are both 1. An interrupt for mode *x* is taken when the hart is in a less privileged mode than *x*, or in *x* with `xIE` = 1. An interrupt delegated to S is never taken in M.
- Interrupts are checked between instructions. To take a trap to mode *x*: `xepc` ← the address of the instruction (for an interrupt, the next instruction to execute); `xcause` and `xtval` as above; `xPIE` ← `xIE`; `xIE` ← 0; `xPP` ← the mode; mode ← *x*; `pc` ← the address from `xtvec`.

### Instructions

Class 9 (system) gets six instructions:

| Instruction | Opcode | Format | Effect |
|-------------|--------|:------:|--------|
| `CSRRW rd, csr, rs1` | `0h93` (= 246) | I | `rd` ← csr; csr ← x[rs1] |
| `CSRRS rd, csr, rs1` | `0h94` (= 247) | I | `rd` ← csr; csr trits where x[rs1] has a non-zero trit take that trit |
| `CSRRC rd, csr, rs1` | `0h95` (= 248) | I | `rd` ← csr; csr trits where x[rs1] has a non-zero trit become 0 |
| `SRET` | `0h96` (= 249) | R | return from a trap to S |
| `MRET` | `0h97` (= 250) | R | return from a trap to M |
| `WFI` | `0h98` (= 251) | R | wait for an interrupt |

- The CSR number goes in `imm15`. It MUST fit 9 trits and be assigned, or decoding raises *illegal-instruction*.
- `CSRRS` and `CSRRC` with `rs1` = `r0` do not write, so they can read a read-only CSR. `CSRRW` always writes.
- `xRET`: mode ← `xPP`; `xIE` ← `xPIE`; `xPIE` ← 1; `xPP` ← U; `pc` ← `xepc`. `MRET` requires M; `SRET` requires S or M.
- `WFI` requires S or M. It MAY return at once; it MUST return when an interrupt becomes ready.
- `ECALL` keeps its encoding; its cause now depends on the mode.

### The minimal environment

- A program starts in M, with every CSR 0.
- An `ECALL` from M is serviced by TVM, as before ([§9.4](../../spec/09-platform.md#94-environment-calls)).
- Any other trap is taken as above. If the `xtvec` it would use is 0, TVM stops and reports the trap, as it does today.

Programs that never write a CSR behave exactly as before, so every existing program and test keeps working.

### Reference model

`tref` does not model chapter 7. As with extension "B", the privileged instructions stop it with `NotModelled`. Programs that test chapter 7 run on TVM alone.

## Alternatives considered

### Two modes, U and S

Simpler to emulate. But then the monitor of the demo and the kernel of M4 would share one mode, and there would be no firmware layer to hide the machine from the kernel.

### A few control registers moved by `MFCR`/`MTCR`

Two simple instructions instead of three. But reading and changing a field would take a read, a tritwise operation and a write. A trap between them could lose an update.

### Bit-style set and clear

`CSRRS` could compute `TMAX` and `CSRRC` `TMIN` with the negated mask. Then "set" could never produce T, and "clear" would turn 1s into T instead of 0. "Write the non-zero trits" and "zero the selected trits" set any trit to any value with at most two instructions, without a read.

### One table of handlers per cause

Direct dispatch, but it needs a table in memory and more state. The vectored mode of `xtvec` gives direct dispatch for interrupts, which is where speed matters.

### A sign bit for interrupts in `xcause`

RISC-V sets the top bit of `xcause` for an interrupt. In balanced ternary the sign is the natural flag, and a handler can test it with one `B3`.

### Removing the minimal environment

Discussed and rejected: every test would wait for the firmware and devices of chapter 9, and the base-set tests would depend on chapter 7.

## Consequences

- Chapters 2, 5 and 9 change: chapter 2 mentions modes, §5.10 points to the cause codes, and chapter 9 says how the minimal environment delivers traps.
- The conformance suite can test traps, delegation, `xRET` and software interrupts in the minimal environment, by setting `mtvec`.
- The reference model checks less of the architecture. Chapter 7 is checked by its own tests and by the conformance suite on TVM.
- Chapter 8 adds `satp`, the page faults and status fields such as `SUM` and `MXR`. Chapter 9 adds the timer that sets the M timer interrupt.
- The timer is the only device that interrupts in M3. The interrupt controller and the block device wait for M4.
