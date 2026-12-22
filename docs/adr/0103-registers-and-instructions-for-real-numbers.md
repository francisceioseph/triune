# ADR-0103: Give real numbers 27 registers of a doubleword, and thirteen instructions

- **Status:** Accepted
- **Date:** 2026-12-22
- **Affects:** a new chapter 13 of the specification, [spec §5.2](../../spec/05-base-instructions.md#52-opcode-map), [§7.3](../../spec/07-privileged.md#73-trap-registers), `tisa`, `tref`, `tvm`, `tas`, `conformance/`, the kernel

## Context

[ADR-0102](0102-ternary-real-numbers.md) proposes two formats, `F27` and `F54`. An addition of two `double`s in software takes about 190 instructions ([ADR-0095](0095-floating-point-in-software.md#consequences)), so the ternary ones need instructions to be of use.

The first draft put the numbers in the general registers, with instructions for `F27` only. The project owner chose registers of their own. That opens three points: how wide they are, how a comparison reaches a branch, and what a change of process saves.

## Decision

**Extension "F"**, OPTIONAL as extension "B" is, and whole or absent. TVM implements it.

### Registers

There are 27, selected by three trits as the general ones are: `f0`, `f1` … `f13` for the positive values and `g1` … `g13` for the negative. `f0` is always 0.

**Each is a doubleword and always holds an `F54`.** Every `F27` is exactly an `F54`, so a register needs no mark of what is in it:

- Loading an `F27` widens it, with no loss.
- An operation for `F27` cuts its result to that format, and the register holds the value that is left. Cutting twice is cutting once, so nothing depends on the way.

### Instructions

Trit t18 is the format of the result: 0 for `F54`, suffix `.D`, and 1 for `F27`, suffix `.W`.

| Instruction | Opcode | Meaning |
|-------------|--------|---------|
| `FADD fd, fs1, fs2` | `0hA1` (= 271) | fs1 + fs2 |
| `FSUB fd, fs1, fs2` | `0hA2` (= 272) | fs1 − fs2 |
| `FMUL fd, fs1, fs2` | `0hA3` (= 273) | fs1 × fs2 |
| `FMA fd, fs1, fs2, fs3` | `0hA4` (= 274) | fs1 × fs2 + fs3, cut once |
| `FDIV fd, fs1, fs2` | `0hA5` (= 275) | fs1 / fs2 |
| `FSQRT fd, fs1` | `0hA6` (= 276) | √fs1 |
| `FCMP rd, fs1, fs2` | `0hA7` (= 277) | the order of two numbers, in a general register |
| `FTOW rd, fs1` | `0hA8` (= 278) | a number as an integer, in a general register |
| `WTOF fd, rs1` | `0hA9` (= 279) | an integer as a number |
| `FLW fd, imm15(rs1)` | `0hB3` (= 300) | load an `F27` |
| `FLD fd, imm15(rs1)` | `0hB6` (= 303) | load an `F54` |
| `FSW fs2, imm15(rs1)` | `0hN3` (= −294) | store cut to an `F27` |
| `FSD fs2, imm15(rs1)` | `0hN6` (= −291) | store an `F54` |

- Class `A` is in R format, `B` in I and `N` in S. The digit of an access is its size in trytes, and stores have the negated class of loads, as in [spec §5.2](../../spec/05-base-instructions.md#52-opcode-map). A field that is not used is zero.
- `FMA` has its third source in trits t15–t17. No other instruction has one.
- `FCMP` and `FTOW` have no format, and their t18 is 0.
- `FTOW` has the rounding modes of `DIV` in t15: toward 0, `FTOW.N` to nearest with ties toward 0, and `FTOW.F` toward −∞. What a word cannot hold gives the nearest word that there is, and a NaN the largest.
- An address MUST be a multiple of 3. Both words of a doubleword are checked before either is read or written, because they can lie on two pages.
- No operation on numbers raises an exception.

**`FCMP` gives −1, 0, 1, or 2 if a NaN is there.** One `B3` against 0 then decides every comparison of C, with false for a NaN but in `!=`:

| Comparison | Operands | `B3` goes there for |
|------------|----------|---------------------|
| `a < b`, `a <= b` | a, b | −1; −1 and 0 |
| `a > b`, `a >= b` | b, a | −1; −1 and 0 |
| `a == b`, `a != b` | a, b | 0; −1 and 1, and so 2 |

**Not needed:** a move is `FADD.D fd, fs, f0`, a negation `FSUB.D fd, f0, fs`, and cutting to `F27` is `FADD.W fd, fs, f0`. All are exact in their format, since there is one zero.

### State

Field `FS` in trit t10 of `mstatus` and `sstatus` says what the 27 registers are worth:

| `FS` | Meaning |
|:----:|---------|
| 0 | off: every instruction of the extension raises *illegal-instruction* |
| T | on, and unchanged since `FS` was written |
| 1 | on and changed: an instruction that writes one of these registers sets it |

It is 0 on reset. The kernel turns them on for a process at its first such instruction, and saves the 26 doublewords only when they changed. A program without real numbers pays nothing. A handler of a signal gets the registers saved in its frame if the process uses them.

## Alternatives considered

### The general registers

This was the first draft. Loads, moves, comparisons and negation would be those that exist, and there would be no new state. It leaves fewer registers for addresses and counters, and an `F54` would need pairs, a new thing for the instruction set. The project owner preferred registers apart.

### Registers of one word, and `F54` in software

It would halve the state. But widening the registers later changes what the kernel saves, the calling convention and every frame of a signal. With registers of a doubleword, instructions for `F54` cost one trit in the encoding.

### Registers that hold either format as it lies in memory

RISC-V does this, and marks the narrow numbers by filling the rest with ones. Reading a register in the wrong format gives a NaN there. PowerPC keeps one format in its registers, as proposed here.

### A comparison for each operator

RISC-V has "equal", "less" and "less or equal", which give 0 or 1. With a branch of three ways one instruction is enough.

### Branches on real numbers

They would save the `FCMP`, but the format of `B3` uses every trit it has.

### Moves of the raw word between the two files

A program can store and load instead. They can be added if variadic calls turn out to need them.

## Consequences

- A sum is one instruction, where one of `double` is about 190.
- A process that uses real numbers has 156 trytes more to save.
- The kernel, `setjmp`, signals, the assembler, the disassembler and the register allocator of `tricc` learn of a second kind of register. This is the larger part of the work.
- `tisa` needs the exact product of two numbers of 46 trits, which has up to 92 and does not fit 128 bits. Its code is written once, for both formats, and `tref` computes with trits of its own, apart from it.
- `F27` in memory is faster to move and half as large, but not faster to compute with.
- Of the four positive classes that were free, two are left.
