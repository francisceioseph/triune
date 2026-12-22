# 7. Privileged Architecture

**Status:** Draft. Decided in [ADR-0023](../docs/adr/0023-privileged-architecture.md). Virtual memory, `satp` and the page faults are in [chapter 8](08-virtual-memory.md).

This chapter defines the state and the instructions that only privileged software uses: privilege modes, control and status registers, traps and interrupts. Unprivileged state is defined in [chapter 2](02-programmer-model.md).

## 7.1 Privilege modes

A hart is always in exactly one **privilege mode**, held as one trit:

| Trit | Mode | Name | Typical software |
|:----:|:----:|------|------------------|
| −1 | U | user | application programs |
| 0 | S | supervisor | the operating system kernel |
| +1 | M | machine | firmware, a monitor |

A larger trit is a more privileged mode. Software in mode *p* MAY use every feature allowed to any mode ≤ *p*.

On reset the hart is in M ([chapter 9](09-platform.md)).

> **Rationale.** The three modes are those of RISC-V. Holding the mode in one trit makes "at least S" a plain integer comparison.

## 7.2 Control and status registers

### Numbers

A **control and status register** (CSR) is named by a **9-trit number** in −9 841 … +9 841, usually written as three heptavintimal digits.

| Trits | Meaning |
|-------|---------|
| t8 | lowest mode that may access the CSR: T = U, 0 = S, 1 = M |
| t7 | access: 0 = read-write, 1 = read-only; T is reserved |
| t0–t6 | index |

An instruction that accesses a CSR raises *illegal-instruction* if the number is not assigned, if the current mode is less privileged than trit t8 allows, or if it writes a read-only CSR.

> **Note.** With t6 = 0, the leading digit tells the class at a glance: `0h0..` is S read-write, `0h9..` is M read-write, `0hC..` is M read-only, `0hU..` is U read-only.

### Assigned registers

| Number | Name | Number | Name | Contents |
|--------|------|--------|------|----------|
| `0h001` (= 1) | `sstatus` | `0h901` (= 6562) | `mstatus` | status (§7.3) |
| | | `0h902` (= 6563) | `medeleg` | exceptions delegated to S (§7.5) |
| | | `0h903` (= 6564) | `mideleg` | interrupts delegated to S (§7.5) |
| `0h004` (= 4) | `sie` | `0h904` (= 6565) | `mie` | interrupts enabled (§7.6) |
| `0h005` (= 5) | `stvec` | `0h905` (= 6566) | `mtvec` | trap vector (§7.3) |
| `0h011` (= 28) | `sscratch` | `0h911` (= 6589) | `mscratch` | any word, for the trap handler |
| `0h012` (= 29) | `sepc` | `0h912` (= 6590) | `mepc` | exception `pc` (§7.3) |
| `0h013` (= 30) | `scause` | `0h913` (= 6591) | `mcause` | trap cause (§7.4) |
| `0h014` (= 31) | `stval` | `0h914` (= 6592) | `mtval` | trap value (§7.4) |
| `0h015` (= 32) | `sip` | `0h915` (= 6593) | `mip` | interrupts pending (§7.6) |
| `0h021` (= 55) | `satp` | | | address translation ([§8.4](08-virtual-memory.md#84-the-satp-register)) |
| | | `0hC01` (= 8749) | `mhartid` | the hart's number; 0 on a single-hart system |
| `0hU01` (= −4373) | `cycle` | | | cycle counter |
| `0hU02` (= −4372) | `instret` | | | instructions retired |

In this chapter, `x` stands for `m` or `s`: `xepc` is `mepc` or `sepc`.

### Fields

A CSR is a word made of **fields**. A field is either the whole word or one trit.

- A field holds only the values its definition lists. **Writing any other value stores 0 in the field.**
- Trits outside every field read 0, and writes to them are ignored.

## 7.3 Trap registers

### mstatus and sstatus

| Trit | Field | Values | Meaning |
|-----:|-------|--------|---------|
| t0 | `SIE` | 0, 1 | interrupts enabled in S |
| t1 | `MIE` | 0, 1 | interrupts enabled in M |
| t3 | `SPIE` | 0, 1 | `SIE` before the last trap to S |
| t4 | `MPIE` | 0, 1 | `MIE` before the last trap to M |
| t6 | `SPP` | T, 0 | the mode before the last trap to S |
| t7 | `MPP` | T, 0, 1 | the mode before the last trap to M |
| t8 | `SUM` | 0, 1 | S may access user pages ([§8.7](08-virtual-memory.md#87-permissions)) |
| t9 | `MXR` | 0, 1 | loads may read execute-only pages ([§8.7](08-virtual-memory.md#87-permissions)) |
| t10 | `FS` | T, 0, 1 | the registers of real numbers: on, off, changed ([§13.7](13-ternary-reals.md#137-state)); 0 without extension "F" |

`sstatus` is a view of `mstatus` that holds only `SIE`, `SPIE`, `SPP`, `SUM`, `MXR` and `FS`. Reading `sstatus` returns those fields of `mstatus`, and writing it writes only them.

### mtvec and stvec

`xtvec` holds the **base** address of the handler for traps taken to mode x, and a **mode** in trit t0:

| t0 | Mode | `pc` on a trap |
|:--:|------|----------------|
| 0 | direct | base |
| 1 | vectored | base for an exception; base + 3*n* for interrupt *n* |

The base is the word with t0 set to 0, which is a multiple of 3. T in t0 is not a valid mode and stores 0.

### mepc and sepc

`xepc` holds the address of the instruction a trap interrupted. Trit t0 always reads 0, so `xepc` is always a multiple of 3.

### mscratch and sscratch

A word that the hardware never changes. A handler typically keeps a pointer to its own stack there.

## 7.4 Traps and causes

A **trap** is an exception or an interrupt that transfers control to a handler.

`xcause` is **positive for an exception and negative for an interrupt**. It is never 0 after a trap.

### Exception codes

| Code | Exception | `xtval` |
|-----:|-----------|---------|
| 1 | *instruction-address-misaligned* | the target address |
| 2 | *instruction-access-fault* | the address that could not be fetched |
| 3 | *illegal-instruction* | the instruction word |
| 4 | *breakpoint* | 0 |
| 5 | *load-address-misaligned* | the effective address |
| 6 | *load-access-fault* | the first address with no memory behind it |
| 7 | *store-address-misaligned* | the effective address |
| 8 | *store-access-fault* | the first address with no memory behind it |
| 9 | *environment-call* from U | 0 |
| 10 | *environment-call* from S | 0 |
| 11 | *environment-call* from M | 0 |
| 12 | *integer-divide-by-zero* | 0 |
| 13 | *invalid-octet* ([§6.10](06-binary-extension.md#610-exceptions)) | the address of the tryte |
| 14 | *instruction-page-fault* ([§8.9](08-virtual-memory.md#89-page-faults-and-the-order-of-checks)) | the virtual address |
| 15 | *load-page-fault* | the virtual address |
| 16 | *store-page-fault* | the virtual address |

Other codes are reserved. While addresses are translated, every address in `xtval` is virtual ([§8.9](08-virtual-memory.md#89-page-faults-and-the-order-of-checks)).

> **Note.** The code of an `ECALL` is 10 + the mode trit.

### Interrupt codes

| *n* | Interrupt | `xcause` |
|----:|-----------|---------:|
| 1 | S software | −1 |
| 2 | M software | −2 |
| 3 | S timer | −3 |
| 4 | M timer | −4 |
| 5 | S external | −5 |
| 6 | M external | −6 |

> **Rationale.** RISC-V marks an interrupt with the top bit of `xcause`. In balanced ternary the sign is the natural flag: a handler tells an interrupt from an exception with one `B3` on `xcause` against `r0`.

## 7.5 Where a trap goes

A trap goes to M unless it is delegated to S:

- An **exception** raised in mode U or S is delegated if trit *k* of `medeleg` is 1, where *k* is its code. An exception raised in M always goes to M.
- An **interrupt** *n* is delegated if trit *n* of `mideleg` is 1.

`medeleg` trits 1 … 16 are fields with values 0 and 1, except trit 11 (*environment-call* from M), which always reads 0. `mideleg` trits 1, 3 and 5 are fields with values 0 and 1. The other trits of both registers always read 0.

> **Note.** As in RISC-V, an interrupt for M cannot be delegated, and a trap never goes to a less privileged mode than the one it was raised in.

## 7.6 Interrupts

### mie, mip, sie and sip

Trit *n* of `mie` enables interrupt *n*, and trit *n* of `mip` shows it pending. Both are fields with values 0 and 1 for *n* = 1 … 6.

- In `mip`, trits 1, 3 and 5 (the S interrupts) can be written by software in M. Trits 2, 4 and 6 are set and cleared only by the platform ([chapter 9](09-platform.md)); writes to them are ignored.
- The platform MAY also hold trit 5 (S external) at 1. That trit then reads 1 when software in M has written 1 to it **or** the platform holds it; a write by software in M changes only what software wrote, and `CSRRS` and `CSRRC` compute the value they write from what software wrote, not from the value they read. On the full platform the interrupt controller holds it ([§9.8](09-platform.md#interrupt-controller)).
- `sie` and `sip` are views of `mie` and `mip` that hold only the trits whose `mideleg` trit is 1. Software in S can write `sip` trit 1 (S software); the other trits of `sip` are read-only through `sip`.

### When an interrupt is taken

An interrupt *n* is **ready** when trit *n* of both `mip` and `mie` is 1. Let x be the mode it goes to (§7.5). A ready interrupt is **taken** when:

- the hart is in a mode less privileged than x, or
- the hart is in x and `xIE` is 1.

An interrupt delegated to S is never taken while the hart is in M.

Interrupts are checked before each instruction starts. If several are taken at once, the one that comes first in this order wins: 6, 2, 4, 5, 1, 3.

## 7.7 Taking a trap

To take a trap to mode x, the hart does, in this order:

```
xepc   ← pc of the instruction that raised the exception,
         or of the next instruction to execute for an interrupt
xcause ← the code of §7.4
xtval  ← the value of §7.4
xPIE   ← xIE
xIE    ← 0
xPP    ← the current mode
mode   ← x
pc     ← the address given by xtvec (§7.3)
```

The instruction that raised an exception has no other effect ([§5.10](05-base-instructions.md#510-exceptions)). No general-purpose register changes.

## 7.8 Instructions

Class `9` (system) holds the privileged instructions, after `ECALL` and `EBREAK`. `SFENCE.VMA`, `0h99` (= 252), is defined with virtual memory in [§8.10](08-virtual-memory.md#810-sfencevma).

| Instruction | Opcode | Format |
|-------------|--------|:------:|
| `CSRRW` | `0h93` (= 246) | I |
| `CSRRS` | `0h94` (= 247) | I |
| `CSRRC` | `0h95` (= 248) | I |
| `SRET` | `0h96` (= 249) | R |
| `MRET` | `0h97` (= 250) | R |
| `WFI` | `0h98` (= 251) | R |

### CSRRW, CSRRS, CSRRC

```
CSRRW  rd, csr, rs1     old ← CSR[csr];  CSR[csr] ← x[rs1];  x[rd] ← old
CSRRS  rd, csr, rs1     old ← CSR[csr];  CSR[csr] ← set(old, x[rs1]);    x[rd] ← old
CSRRC  rd, csr, rs1     old ← CSR[csr];  CSR[csr] ← clear(old, x[rs1]);  x[rd] ← old
```

where, trit by trit:

```
set(c, m)   = m if m ≠ 0, else c
clear(c, m) = 0 if m ≠ 0, else c
```

- The CSR number is held in `imm15`. A number that does not fit 9 trits, or is not assigned, raises *illegal-instruction* when the instruction is decoded.
- `CSRRS` and `CSRRC` with `rs1` = `r0` do not write the CSR, so they may read a read-only CSR. `CSRRW` always writes, even when `rs1` = `r0`.
- The value written passes through the field rules of §7.2. `x[rd]` receives the value before the write.

> **Rationale.** A bit-style "set" (`TMAX`) could never store T, and a bit-style "clear" with a negated mask (`TMIN`) would turn a 1 into T instead of 0. With `set` and `clear` as above, two instructions set any trit to any value, and neither needs a read first.

### SRET, MRET

```
MRET    mode ← MPP;  MIE ← MPIE;  MPIE ← 1;  MPP ← U;  pc ← mepc
SRET    mode ← SPP;  SIE ← SPIE;  SPIE ← 1;  SPP ← U;  pc ← sepc
```

`MRET` raises *illegal-instruction* outside M. `SRET` raises *illegal-instruction* in U.

### WFI

`WFI` stalls the hart until an interrupt is ready (§7.6), whether or not it will be taken, then continues at `pc + 3`. An implementation MAY treat `WFI` as a no-op. `WFI` raises *illegal-instruction* in U.

### Pseudo-instructions (informative)

| Pseudo-instruction | Expansion |
|--------------------|-----------|
| `CSRR rd, csr` | `CSRRS rd, csr, r0` |
| `CSRW csr, rs` | `CSRRW r0, csr, rs` |
| `CSRS csr, rs` | `CSRRS r0, csr, rs` |
| `CSRC csr, rs` | `CSRRC r0, csr, rs` |

## 7.9 Counters

`cycle` counts clock cycles, including those of an instruction that raises an exception, and `instret` counts instructions that completed without a trap. Both wrap at 27 trits. They are read-only and every mode may read them.

> **Note.** TVM counts one cycle for each instruction it starts. `cycle` and `instret` differ only by the instructions that trapped.

## 7.10 Example (informative)

This handler in M takes an `ECALL` from U and returns to the instruction after it:

```
handler:  CSRRW  sp, mscratch, sp   ; swap sp with the handler's stack
          SW     t0, -3(sp)
          CSRR   t0, mepc
          ADDI   t0, t0, 3          ; skip the ECALL
          CSRW   mepc, t0
          LW     t0, -3(sp)
          CSRRW  sp, mscratch, sp
          MRET
```

`MPP` is U after the trap, so `MRET` returns to U.

## 7.11 Open questions

- Machine-level counters that M can write, and enables that hide `cycle` and `instret` from U.
- Whether `xtval` should hold the instruction word for more exceptions than *illegal-instruction*.
