# 2. Programmer Model

**Status:** Draft

This chapter describes the architectural state visible to unprivileged software. Privileged state (modes, control and status registers, traps) is described in [chapter 7](07-privileged.md), and page tables in chapter 8. Extension "F" adds registers of real numbers ([§13.4](13-ternary-reals.md#134-registers)).

## 2.1 General-purpose registers

TISA has **27 general-purpose registers**, each one word (27 trits) wide.

A register is selected by a **3-trit register field**, whose balanced value ranges over −13 … +13. Register names follow the field value:

| Field value | Name | Notes |
|------------:|------|-------|
| 0 | `r0` | Hard-wired to zero. Reads return 0; writes are discarded. |
| +1 … +13 | `p1` … `p13` | "Positive" registers. |
| −1 … −13 | `n1` … `n13` | "Negative" registers. |

All registers other than `r0` are architecturally identical. Their roles (stack pointer, return address, arguments, saved registers) are fixed by the **ABI**, not by the ISA; see [ABI conventions](#23-abi-conventions-informative).

> **Rationale.** 3 trits select exactly 27 registers, the same count as trits in a word. Using the balanced field value as the register's identity puts the zero register at the center of the register file. A biased encoding (0 … 26) was considered and rejected because it would introduce the only unsigned number in the encoding.

## 2.2 Program counter

The **program counter** `pc` is one word wide and holds the address of the current instruction. It is not a general-purpose register; it is read with `AUIPC`-style instructions and changed only by control-transfer instructions (chapter 5).

`pc` MUST always be a multiple of 3 (instructions are word-aligned; see chapter 3). An attempt to transfer control to a misaligned address raises an *instruction-address-misaligned* exception.

## 2.3 ABI conventions (informative)

The register roles below are listed here for orientation. The C ABI defines them normatively, with the rest of the calling convention, in [chapter 11](11-c-abi.md#114-registers).

| Register | ABI name | Role | Saved by |
|----------|----------|------|----------|
| `r0` | `zero` | Constant 0 | n/a |
| `p1` | `ra` | Return address | caller |
| `p2` | `sp` | Stack pointer | callee |
| `p3` | `gp` | Global pointer | n/a |
| `p4` | `tp` | Thread pointer | n/a |
| `p5`–`p10` | `a0`–`a5` | Arguments / return values | caller |
| `p11`–`p13` | `t0`–`t2` | Temporaries | caller |
| `n1`–`n10` | `s0`–`s9` | Saved registers (`s0` = frame pointer) | callee |
| `n11`–`n13` | `t3`–`t5` | Temporaries | caller |

## 2.4 No condition flags

TISA has **no flags register**. Comparisons write their result into a general-purpose register as a trit-valued word (−1, 0 or +1), and branches test registers directly.

> **Rationale.** Flags are implicit shared state that complicates out-of-order hardware, emulators and compilers alike. In balanced ternary a single comparison result already encodes less / equal / greater, so one register holds what binary ISAs spread over several flags.

## 2.5 Execution model

- Instructions execute one at a time, in program order, as observed by the executing processor ("hart").
- A TRIUNE system MAY have several harts; the memory model between harts is specified in chapter 3.
- Unprivileged software MUST NOT be able to observe whether the implementation is pipelined, cached or emulated, except through timing.
