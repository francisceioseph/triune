# 4. Instruction Encoding

**Status:** Draft. Field layouts are proposals; opcode values are not yet assigned.

## 4.1 Principles

1. **Fixed length.** Every instruction is exactly one word (27 trits) and word-aligned.
2. **Fixed register slots.** Register fields always occupy the same trits, so a decoder can read registers before it knows the instruction format.
3. **Balanced immediates.** Immediates are balanced-ternary integers used as-is. There is no sign extension because there is no sign; a short immediate is widened by padding with `0` trits.

> **Rationale.** Principle 3 is one of balanced ternary's quiet advantages. On binary RISC machines, building a 32-bit constant from a 20-bit "upper" and a 12-bit sign-extended "lower" part needs a +1 correction whenever the lower part is negative. In TISA, splitting a constant's trits into two fields always works directly (see §4.5).

## 4.2 Fields

| Field | Trits | Width | Meaning |
|-------|-------|------:|---------|
| `op` | t0–t5 | 6 | Major opcode (729 values) |
| `A` | t6–t8 | 3 | Register slot A: usually destination `rd` |
| `B` | t9–t11 | 3 | Register slot B: usually first source `rs1` |
| `C` | t12–t14 | 3 | Register slot C: usually second source `rs2` |
| `fn` | t15–t26 | 12 | Function code, in R-format only |
| `imm15` | t12–t26 | 15 | Immediate, range ±7 174 453 |
| `imm18` | t9–t26 | 18 | Immediate, range ±193 710 244 |
| `offN`, `offZ`, `offP` | t12–t16, t17–t21, t22–t26 | 5 each | Branch offsets, range ±121 each |

## 4.3 Formats

```
 t26                                                    t0
 ┌──────────────────────────┬───────┬───────┬───────┬──────────────┐
 │           fn (12)        │ C (3) │ B (3) │ A (3) │   op (6)     │  R
 ├──────────────────────────┴───────┼───────┼───────┼──────────────┤
 │             imm15 (15)           │ B (3) │ A (3) │   op (6)     │  I / S
 ├──────────────────────────────────┴───────┼───────┼──────────────┤
 │                imm18 (18)                │ A (3) │   op (6)     │  U / J
 ├──────────┬──────────┬──────────┬─────────┼───────┼──────────────┤
 │ offP (5) │ offZ (5) │ offN (5) │  B (3)  │ A (3) │   op (6)     │  B3
 └──────────┴──────────┴──────────┴─────────┴───────┴──────────────┘
```

| Format | Used for | Slot A | Slot B | Slot C / immediate |
|--------|----------|--------|--------|--------------------|
| **R** | register–register operations | `rd` | `rs1` | `rs2`, plus `fn` |
| **I** | register–immediate operations, loads, `JALR` | `rd` | `rs1` | `imm15` |
| **S** | stores | `rs2` (value) | `rs1` (base) | `imm15` |
| **U** | `LUI`, `AUIPC` | `rd` | n/a | `imm18` |
| **J** | `JAL` | `rd` | n/a | `imm18` |
| **B3** | three-way branch | `rs1` | `rs2` | `offN`, `offZ`, `offP` |

> **Note.** In S-format the register in slot A is a *source*. This keeps the base register in slot B for every memory instruction, at the cost of slot A not always being a destination.

## 4.4 The three-way branch

`B3 rs1, rs2, offN, offZ, offP` compares `x[rs1]` with `x[rs2]` and continues at one of three targets:

```
c ← sign(x[rs1] − x[rs2])          (−1, 0 or +1)
off ← offN if c = −1;  offZ if c = 0;  offP if c = +1
pc ← pc + 3 × off
```

Offsets count instructions (3 trytes each), so each target lies within ±121 instructions. An offset of +1 means "fall through to the next instruction."

Every two-way conditional branch of a binary ISA is a special case:

| Binary idiom | B3 equivalent |
|--------------|---------------|
| `beq rs1, rs2, L` | `B3 rs1, rs2, +1, L, +1` |
| `blt rs1, rs2, L` | `B3 rs1, rs2, L, +1, +1` |
| `bge rs1, rs2, L` | `B3 rs1, rs2, +1, L, L` |

and a single B3 replaces the two branches a binary machine needs for a three-way decision (for example, the core of binary search or of a `memcmp`-style comparison).

> **Rationale.** A ±121-instruction reach is short. Longer conditional jumps use B3 to skip over a `JAL`. The trade-off favors one natively ternary branch with three targets over a longer reach.

## 4.5 Building constants

Any word constant *v* splits into its high 18 trits *h* and low 9 trits *l*, with *v* = *h* × 3⁹ + *l*:

```
LUI   rd, h          ; rd ← h × 3⁹
ADDI  rd, rd, l      ; rd ← rd + l      (|l| ≤ 9 841, always fits imm15)
```

No correction term is ever needed, because the low trits of a balanced number are themselves a balanced number.

## 4.6 Reserved encodings

- The all-zero word (`0h000000000`) MUST be an illegal instruction, so that executing zeroed memory traps.
- Opcode values whose field is all `1`s or all `T`s are reserved for future extensions requiring longer instruction formats.

## 4.7 Initial instruction list (non-final)

The base instruction set (chapter 5) is expected to contain at least the following. Opcode values will be assigned when the list is stable.

| Group | Instructions |
|-------|--------------|
| Arithmetic | `ADD`, `SUB`, `ADDI`, `MUL`, `MULH`, `DIV`, `REM` |
| Comparison | `CMP rd, rs1, rs2` (rd ← sign(rs1 − rs2)), `CMPI` |
| Tritwise logic | `TMIN`, `TMAX`, `TMUL`, `TSUM`, `TCONS`, and immediate forms (see [ternary logic](../docs/foundations/02-ternary-logic.md)) |
| Shifts | `SHL`, `SHR` (round-to-nearest), immediate forms |
| Memory | `LT` / `ST` (tryte), `LW` / `SW` (word), `LD` / `SD` (doubleword) |
| Control | `B3`, `JAL`, `JALR`, `LUI`, `AUIPC` |
| System | `ECALL`, `EBREAK` |
| Extension "B" | `WRAPU`, `WRAPS` (reduce to an *n*-bit binary range), `BAND`, `BOR`, `BXOR`, `BSHL`, `BSHR` |

> **Note.** Negation needs no instruction: `SUB rd, r0, rs` or, tritwise, `TMUL` with an all-`T` mask.

## 4.8 Open questions

- Should `DIV` round toward zero (matching C) or to nearest (matching the ternary shift)? Probably both, distinguished by `fn`.
- A compressed (one-tryte or two-tryte) instruction format for code density.
- A general "truth-table" instruction applying any of the 19 683 binary ternary operators, encoded as a tryte (see [ternary logic §2.5](../docs/foundations/02-ternary-logic.md#25-how-many-operators-are-there)).
- Whether 6 opcode trits are too many; 5 trits (243 opcodes) would widen immediates by one trit.
