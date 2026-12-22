# 5. Base Instruction Set

**Status:** Draft

This chapter defines every instruction of the TISA **base instruction set**: its opcode, format, assembly syntax and exact semantics. Encoding formats and field positions are defined in [chapter 4](04-instruction-encoding.md). The binary interoperability extension is defined in [chapter 6](06-binary-extension.md).

## 5.1 Conventions

### Pseudocode helpers

In addition to the conventions of [spec/README.md](README.md#pseudocode):

| Helper | Meaning |
|--------|---------|
| `wrap27(v)` | *v* reduced into the 27-trit balanced range ([§1.3](01-data-types.md#13-overflow-and-wrapping)) |
| `sign(v)` | −1, 0 or +1 according to the sign of *v* |
| `trit(v, i)` | trit t*i* of the 27-trit value *v*, for 0 ≤ *i* ≤ 26 |
| `fromTrits(t₀ … t₂₆)` | the word whose trits are t₀ … t₂₆ |
| `tritwise(f, a, b)` | `fromTrits(f(trit(a,0), trit(b,0)), …, f(trit(a,26), trit(b,26)))` |
| `M3(a)` | the word stored in trytes `a`, `a+1`, `a+2` (little-endian, [§3.2](03-memory-model.md#32-multi-tryte-values)) |
| `raise(e)` | raise exception *e* (§5.10); the instruction has no other effect |

Immediates are balanced integers and are used by value; widening an immediate to 27 trits pads it with `0` trits, which does not change its value.

### Program counter

Unless an instruction's semantics assign `pc`, then after the instruction completes:

```
pc ← wrap27(pc + 3)
```

### The zero register

Writes to `r0` are discarded. An instruction whose destination is `r0` still performs every other effect: memory accesses, exceptions and `pc` updates.

### Strict decoding

A field that an instruction does not use (for example `fn` in most R-format instructions) MUST be zero. An instruction word with a non-zero unused field, or with an unassigned opcode, raises *illegal-instruction*.

> **Rationale.** Rejecting non-zero reserved fields today keeps them available for future extensions without ambiguity: no existing program can depend on them being ignored. See [ADR-0005](../docs/adr/0005-opcode-map-and-strict-decoding.md).

## 5.2 Opcode map

An opcode is 6 trits, written as two heptavintimal digits: the **class** digit (trits t3–t5) and the **operation** digit (trits t0–t2).

The map is symmetric. **Negating the class digit turns a register form into its immediate form**, and a load into the matching store:

| Class | Group | Negated class | Group |
|:-----:|-------|:-------------:|-------|
| `1` | Arithmetic, register–register | `Z` (−1) | Arithmetic, register–immediate |
| `2` | Tritwise, register–register | `Y` (−2) | Tritwise, register–immediate |
| `3` | Loads | `X` (−3) | Stores |
| `4` | Control transfer | `W` (−4) | *reserved* |
| `5` | Upper immediates | `V` (−5) | *reserved* |
| `6` | Extension "B", register–register | `U` (−6) | Extension "B", register–immediate |
| `7` | Extension "B", octet loads | `S` (−7) | Extension "B", octet stores |
| `8` | Atomic loads | `R` (−8) | Atomic stores |
| `9` | System | `Q` (−9) | *reserved* |
| `A` | Extension "F", computation | `P` (−10) | *reserved* |
| `B` | Extension "F", loads | `N` (−11) | Extension "F", stores |

Within a class, the operation digit is chosen so that related instructions share it (`ADD`/`ADDI` both use operation `1`; `LW`/`SW` both use `3`, the access size in trytes).

| Instruction | Opcode | Format | | Instruction | Opcode | Format |
|-------------|--------|:------:|-|-------------|--------|:------:|
| `ADD` | `0h11` (= 28) | R | | `ADDI` | `0hZ1` (= −26) | I |
| `SUB` | `0h12` (= 29) | R | | | | |
| `MUL` | `0h13` (= 30) | R | | | | |
| `MULH` | `0h14` (= 31) | R | | | | |
| `DIV` | `0h15` (= 32) | R | | | | |
| `REM` | `0h16` (= 33) | R | | | | |
| `CMP` | `0h17` (= 34) | R | | `CMPI` | `0hZ7` (= −20) | I |
| `SH` | `0h18` (= 35) | R | | `SHI` | `0hZ8` (= −19) | I |
| `TMIN` | `0h21` (= 55) | R | | `TMINI` | `0hY1` (= −53) | I |
| `TMAX` | `0h22` (= 56) | R | | `TMAXI` | `0hY2` (= −52) | I |
| `TMUL` | `0h23` (= 57) | R | | `TMULI` | `0hY3` (= −51) | I |
| `TSUM` | `0h24` (= 58) | R | | `TSUMI` | `0hY4` (= −50) | I |
| `TCONS` | `0h25` (= 59) | R | | `TCONSI` | `0hY5` (= −49) | I |
| `LT` | `0h31` (= 82) | I | | `ST` | `0hX1` (= −80) | S |
| `LW` | `0h33` (= 84) | I | | `SW` | `0hX3` (= −78) | S |
| `JAL` | `0h41` (= 109) | J | | | | |
| `JALR` | `0h42` (= 110) | I | | | | |
| `B3` | `0h43` (= 111) | B3 | | | | |
| `LUI` | `0h51` (= 136) | U | | | | |
| `AUIPC` | `0h52` (= 137) | U | | | | |
| `ECALL` | `0h91` (= 244) | R | | | | |
| `EBREAK` | `0h92` (= 245) | R | | | | |

The atomic accesses of class `8` and `R` (`LR.W`, `SC.W`) are defined in [§8.11](08-virtual-memory.md#811-atomic-access). The privileged instructions of class `9` are defined in [§7.8](07-privileged.md#78-instructions) (`CSRRW`, `CSRRS`, `CSRRC`, `SRET`, `MRET`, `WFI`) and [§8.10](08-virtual-memory.md#810-sfencevma) (`SFENCE.VMA`). Those of extension "F" are in [§13.5](13-ternary-reals.md#135-computation) and [§13.6](13-ternary-reals.md#136-loads-and-stores). Every opcode not listed in these places is unassigned. Opcode `0h00` is permanently illegal, so that executing zeroed memory traps ([§4.6](04-instruction-encoding.md#46-reserved-encodings)).

## 5.3 Integer arithmetic

### ADD, SUB, ADDI

```
ADD   rd, rs1, rs2      x[rd] ← wrap27(x[rs1] + x[rs2])
SUB   rd, rs1, rs2      x[rd] ← wrap27(x[rs1] − x[rs2])
ADDI  rd, rs1, imm15    x[rd] ← wrap27(x[rs1] + imm15)
```

Overflow wraps silently. There is no subtract-immediate; use `ADDI` with a negated immediate.

### MUL, MULH

```
MUL   rd, rs1, rs2      p ← x[rs1] × x[rs2]                 (exact, at most 54 trits)
                        x[rd] ← wrap27(p)                    low word of p
MULH  rd, rs1, rs2      x[rd] ← (p − wrap27(p)) / 3²⁷        high word of p
```

For any operands, `p = MULH × 3²⁷ + MUL` holds exactly: the two results are the high and low words of the 54-trit product.

> **Note.** Binary ISAs need three high-multiply instructions (signed × signed, unsigned × unsigned, signed × unsigned). TISA needs one, because there is only one kind of integer.

**Example.** 3²⁶ × 9 = 3²⁸ = 3 × 3²⁷: `MUL` yields 0 and `MULH` yields 3.

### DIV, REM

```
DIV   rd, rs1, rs2      x[rd] ← q
REM   rd, rs1, rs2      x[rd] ← r
```

where *a* = x[rs1], *b* = x[rs2], and *q*, *r* are the unique integers with *a* = *q* × *b* + *r* selected by the **rounding mode** in trit t15 of the `fn` field. All other `fn` trits MUST be zero.

| t15 | Mode | Assembly suffix | *q* is | Sign of non-zero *r* |
|:---:|------|-----------------|--------|----------------------|
| `0` | truncate | `DIV`, `REM` | *a* / *b* rounded toward zero | same as *a* |
| `1` | nearest | `DIV.N`, `REM.N` | *a* / *b* rounded to nearest, **ties toward zero** | either; \|*r*\| ≤ \|*b*\| / 2 |
| `T` | floor | `DIV.F`, `REM.F` | *a* / *b* rounded toward −∞ | same as *b* |

If *b* = 0, the instruction raises *integer-divide-by-zero*.

| *a* | *b* | truncate (*q*, *r*) | nearest (*q*, *r*) | floor (*q*, *r*) |
|----:|----:|:-------------------:|:------------------:|:----------------:|
| 7 | 2 | 3, 1 | 3, 1 | 3, 1 |
| −7 | 2 | −3, −1 | −3, −1 | −4, 1 |
| 8 | 3 | 2, 2 | 3, −1 | 2, 2 |
| −8 | 3 | −2, −2 | −3, 1 | −3, 1 |
| 8 | −3 | −2, 2 | −3, −1 | −3, −1 |
| −8 | −3 | 2, −2 | 3, 1 | 2, −2 |

> **Note.** Truncate mode implements C's `/` and `%`. Floor mode implements the `//` and `%` of Python and the `div`/`mod` of Haskell. Nearest mode matches what a ternary right shift does for powers of three (§5.6).
>
> Division cannot overflow. In two's complement, `INT_MIN / −1` has no representable result; the balanced range is symmetric, so every quotient fits.

The rationale for these choices is in [ADR-0006](../docs/adr/0006-division-rounding-modes.md).

## 5.4 Comparison

```
CMP   rd, rs1, rs2      x[rd] ← sign(x[rs1] − x[rs2])        (exact, never wraps)
CMPI  rd, rs1, imm15    x[rd] ← sign(x[rs1] − imm15)
```

The result is −1, 0 or +1: one trit, in t0, of the destination word. It can be branched on with `B3 rd, r0, …`, used as a tritwise mask, or multiplied directly.

**Example.** `CMP` followed by `MUL` computes the absolute value without a branch: `CMP t0, a0, r0` then `MUL a0, a0, t0`.

## 5.5 Tritwise logic

```
TMIN   rd, rs1, rs2     x[rd] ← tritwise(min,  x[rs1], x[rs2])
TMAX   rd, rs1, rs2     x[rd] ← tritwise(max,  x[rs1], x[rs2])
TMUL   rd, rs1, rs2     x[rd] ← tritwise(×,    x[rs1], x[rs2])
TSUM   rd, rs1, rs2     x[rd] ← tritwise(⊕,    x[rs1], x[rs2])
TCONS  rd, rs1, rs2     x[rd] ← tritwise(cons, x[rs1], x[rs2])
```

where ⊕ is addition modulo 3 into {T, 0, 1} and cons(*a*, *b*) = *a* if *a* = *b*, else 0. Truth tables are in [Ternary Logic](../docs/foundations/02-ternary-logic.md).

The immediate forms `TMINI`, `TMAXI`, `TMULI`, `TSUMI` and `TCONSI` use `imm15` in place of x[rs2]. Because the immediate is padded with `0` trits, trits t15–t26 of the result are min(·, 0), max(·, 0), 0, unchanged and 0 respectively.

> **Note.** There is no tritwise NOT instruction. Inverting every trit of a balanced-ternary number *is* arithmetic negation: `SUB rd, r0, rs`.

## 5.6 Shifts

TISA has a single shift instruction whose amount is signed: **positive shifts left, negative shifts right**.

```
SH    rd, rs1, rs2      x[rd] ← shift(x[rs1], x[rs2])
SHI   rd, rs1, imm15    x[rd] ← shift(x[rs1], imm15)

shift(v, k):
    if k ≥ 27 or k ≤ −27:  return 0
    if k ≥ 0:   return wrap27(v × 3ᵏ)                       trits move up, 0s enter at t0
    else:       return fromTrits(trit(v, −k), …, trit(v, 26), 0, …, 0)
```

A right shift by *n* discards the low *n* trits, which **divides by 3ⁿ and rounds to the nearest integer** ([foundations §1.9](../docs/foundations/01-balanced-ternary.md#19-shifting-and-rounding)). Because the result is the same as `DIV.N` by 3ⁿ and there is no sign trit to replicate, there is no distinction between "logical" and "arithmetic" shifts.

> **Rationale.** One instruction with a signed amount replaces the three shifts of a binary ISA. See [ADR-0007](../docs/adr/0007-signed-shift-amount.md).

## 5.7 Loads and stores

The effective address of every memory instruction is

```
ea ← wrap27(x[rs1] + imm15)
```

```
LT   rd, imm15(rs1)     x[rd] ← M[ea]                          tryte, value in ±9 841
LW   rd, imm15(rs1)     x[rd] ← M3(ea)                         word; ea mod 3 MUST be 0
ST   rs2, imm15(rs1)    M[ea] ← trits t0–t8 of x[rs2]
SW   rs2, imm15(rs1)    M3(ea) ← x[rs2]                        ea mod 3 MUST be 0
```

- `LT` places the tryte's value in `rd`; the upper trits are 0. No sign extension is needed or possible.
- `ST` stores trits t0–t8 of the source, i.e. the value wrap₉(x[rs2]) ([§1.3](01-data-types.md#13-overflow-and-wrapping)); the upper trits are ignored.
- A misaligned `LW` raises *load-address-misaligned*; a misaligned `SW` raises *store-address-misaligned*. Alignment uses the Euclidean modulus ([§3.3](03-memory-model.md#33-alignment)).
- A load from an address with no memory behind it raises *load-access-fault*; a store raises *store-access-fault* ([§3.1](03-memory-model.md#31-address-space)). Alignment is checked first. If any tryte of a word access is unbacked, the whole access faults and no tryte is written.

There are no doubleword loads or stores in the base set; a doubleword is accessed as two words.

## 5.8 Control transfer

Branch and jump offsets count **instructions**, not trytes, and are relative to the address of the branch itself.

```
JAL   rd, imm18             x[rd] ← wrap27(pc + 3)
                            pc ← wrap27(pc + 3 × imm18)

JALR  rd, rs1, imm15        t ← wrap27(x[rs1] + imm15)
                            if t mod 3 ≠ 0: raise(instruction-address-misaligned)
                            x[rd] ← wrap27(pc + 3)
                            pc ← t

B3    rs1, rs2, offN, offZ, offP
                            c ← sign(x[rs1] − x[rs2])          (exact, never wraps)
                            off ← offN if c = −1, offZ if c = 0, offP if c = +1
                            pc ← wrap27(pc + 3 × off)
```

- `JAL` reaches ±193 710 244 instructions. `JALR` jumps to an absolute address held in a register.
- `JALR` reads `x[rs1]` before writing `x[rd]`, so `rd` and `rs1` may be the same register.
- `B3` is described in [§4.4](04-instruction-encoding.md#44-the-three-way-branch). An offset of +1 falls through to the next instruction; an offset of 0 loops on the branch itself.

> **Note.** Since `pc` is always a multiple of 3 and offsets are scaled by 3, `JAL` and `B3` can never produce a misaligned target. Only `JALR` needs the check.

### Upper immediates

```
LUI    rd, imm18            x[rd] ← imm18 × 3⁹
AUIPC  rd, imm18            x[rd] ← wrap27(pc + imm18 × 3⁹)
```

`LUI` followed by `ADDI` builds any word constant ([§4.5](04-instruction-encoding.md#45-building-constants)). `AUIPC` followed by `ADDI`, `JALR` or a load/store reaches any address relative to `pc`.

## 5.9 System instructions

```
ECALL                       raise(environment-call)
EBREAK                      raise(breakpoint)
```

Both use the R format with every field other than `op` equal to zero. `ECALL` requests a service from the execution environment: the software in a more privileged mode, or TVM itself in the minimal environment ([§9.4](09-platform.md#94-environment-calls)). `EBREAK` transfers control to a debugger.

## 5.10 Exceptions

The base instruction set can raise the following exceptions. When addresses are translated, loads, stores and fetches can also raise the page faults of [§8.9](08-virtual-memory.md#89-page-faults-and-the-order-of-checks). How an exception is delivered (trap vector, saved state, privilege change) and its cause code are defined in [chapter 7](07-privileged.md#74-traps-and-causes). The minimal environment of [chapter 9](09-platform.md#94-environment-calls) services some exceptions itself and stops at others.

| Exception | Raised by |
|-----------|-----------|
| *illegal-instruction* | an unassigned opcode, or a non-zero unused field (§5.1) |
| *instruction-address-misaligned* | `JALR` with a target that is not a multiple of 3 |
| *load-address-misaligned* | `LW` with an effective address that is not a multiple of 3 |
| *store-address-misaligned* | `SW` with an effective address that is not a multiple of 3 |
| *instruction-access-fault* | fetching an instruction from an address with no memory behind it |
| *load-access-fault* | a load from an address with no memory behind it |
| *store-access-fault* | a store to an address with no memory behind it |
| *integer-divide-by-zero* | `DIV`, `REM` (any mode) with x[rs2] = 0 |
| *environment-call* | `ECALL` |
| *breakpoint* | `EBREAK` |

When an instruction raises an exception it has no architectural effect: no register or memory is written and `pc` is unchanged. Only the `cycle` counter of [§7.9](07-privileged.md#79-counters) advances. For *instruction-access-fault*, `pc` is the address that could not be fetched.

## 5.11 Pseudo-instructions (informative)

Assemblers SHOULD accept the following, which expand to base instructions.

| Pseudo-instruction | Expansion | Meaning |
|--------------------|-----------|---------|
| `NOP` | `ADDI r0, r0, 0` | do nothing |
| `MV rd, rs` | `ADDI rd, rs, 0` | copy |
| `NEG rd, rs` | `SUB rd, r0, rs` | negate (= tritwise NOT) |
| `LI rd, v` | `ADDI rd, r0, v`, or `LUI` + `ADDI` | load constant |
| `J L` | `JAL r0, L` | jump |
| `CALL L` | `JAL ra, L` | call |
| `RET` | `JALR r0, ra, 0` | return |
| `BEQ a, b, L` | `B3 a, b, +1, L, +1` | branch if equal |
| `BNE a, b, L` | `B3 a, b, L, +1, L` | branch if not equal |
| `BLT a, b, L` | `B3 a, b, L, +1, +1` | branch if less |
| `BLE a, b, L` | `B3 a, b, L, L, +1` | branch if less or equal |
| `BGT a, b, L` | `B3 a, b, +1, +1, L` | branch if greater |
| `BGE a, b, L` | `B3 a, b, +1, L, L` | branch if greater or equal |
| `SIGN rd, rs` | `CMP rd, rs, r0` | sign as −1, 0, +1 |
| `SHL rd, rs, n` | `SHI rd, rs, n` | shift left by constant *n* |
| `SHR rd, rs, n` | `SHI rd, rs, −n` | shift right by constant *n* (round to nearest) |

## 5.12 Worked example (informative)

Sum the integers 1 … *n*. On entry `a0` = *n*; on return `a0` = 1 + 2 + … + *n* (0 if *n* ≤ 0). ABI register names are from [§2.3](02-programmer-model.md#23-abi-conventions-informative).

| # | Assembly | Word |
|--:|----------|------|
| 0 | `sum:  ADDI  t0, zero, 0` | `0hBZ1` (= 7993) |
| 1 | `loop: B3    a0, zero, done, done, +1` | `0h31940543` (= 31899749781) |
| 2 | `      ADD   t0, t0, a0` | `0h5BB11` (= 2881765) |
| 3 | `      ADDI  a0, a0, −1` | `0hZ55Z1` (= −429407) |
| 4 | `      JAL   zero, loop` | `0hX041` (= −58940) |
| 5 | `done: ADDI  a0, t0, 0` | `0hB5Z1` (= 220132) |
| 6 | `      JALR  zero, ra, 0` | `0h1042` (= 19793) |

The single `B3` at #1 replaces the "branch if less or equal to zero" pair a binary machine would need: offsets `offN` = `offZ` = +4 (to `done`) and `offP` = +1 (fall through). `JAL` at #4 has offset −3.

**Decoding #3 by hand.** `0hZ55Z1` splits, from the right, into digits `1` and `Z` (opcode `0hZ1` = `ADDI`), `5` (slot A = `p5` = `a0`), `5` (slot B = `a0`), and `Z` (imm15 = −1).

**Encoding #1 by hand.** `op` = `0h43`, A = `a0` = 5, B = `zero` = 0, `offN` = 4, `offZ` = 4, `offP` = 1, so the word is 111 + 5 × 3⁶ + 0 × 3⁹ + 4 × 3¹² + 4 × 3¹⁷ + 1 × 3²² = 31 899 749 781.
