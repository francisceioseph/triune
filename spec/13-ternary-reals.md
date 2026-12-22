# 13. Real Numbers in Balanced Ternary (Extension "F")

**Status:** Draft

This chapter defines two formats of real numbers and what an operation on them gives. The decisions are in [ADR-0102](../docs/adr/0102-ternary-real-numbers.md).

The extension is OPTIONAL. An implementation has the whole of it or nothing.

> **Note.** These are not the formats of IEEE 754, which C programs expect as `float` and `double` and which Tri-C has in software ([§11.1](11-c-abi.md)). A number moves between the two only by a conversion.

## 13.1 Formats

| | `F27` | `F54` |
|---|------:|------:|
| Size | a word | a doubleword |
| Exponent field *k*, on top | 6 trits, t21–t26 | 9 trits, t45–t53 |
| Fraction *g*, below | 21 trits, t0–t20 | 45 trits, t0–t44 |
| *F*, trits of the fraction | 21 | 45 |
| *b*, bias | 182 | 4921 |
| Largest exponent field | 364 | 9841 |

A number is one balanced integer *w* = *k* × 3ᶠ + *g*. Its value for *w* ≥ 0 is:

| *k* | Value |
|-----|-------|
| 0 | *g* × 3^(1 − *b* − *F*) |
| 1 … largest − 1 | (3ᶠ + *g*) × 3^(*k* − *b* − *F*) |
| largest | ∞ or NaN ([§13.3](#133-what-is-no-number)) |

The value of −*w* is the opposite of the value of *w*.

> **Note.** The leading trit of a number is never 0, so it is not stored, and 3ᶠ stands for it. The bias of `F27` is 182 = `0t1T1T1T`, and that of `F54` is 4921 = `0t1T1T1T1T1`.

It follows that:

- There is one zero, whose integer is 0.
- Negating a number is negating its integer.
- For two values that are no NaN, the order of the numbers is the order of the integers.
- Every `F27` is exactly an `F54`.

In memory an `F54` is a doubleword with the low word at the lower address ([§3.2](03-memory-model.md)).

Some numbers of `F27`:

| Word | Value |
|------|-------|
| `0h7S0000000` (= 1903784282946) | 1 |
| `0h7U0000000` (= 1914244636149) | 3 |
| `0h700000000` (= 1977006755367) | 3⁷ |
| `0h1` (= 1) | 3⁻²⁰², the least above 0 |
| `0hDCDDDDDDD` (= 3802338389290) | the largest |

## 13.2 Results

An operation gives the number that is left when its exact result is **cut** to a format:

1. The leading trit of the result, the most significant one that is not 0, has some place *e*: it stands for ±3ᵉ.
2. The trits at the places *e* − *F* and above are kept, but none below the place 1 − *b* − *F*. The others are dropped.
3. If what is left is beyond the largest number, the result is ∞ with its sign.

The trits of a result whose expansion in balanced ternary is not unique, as that of 1 / 2, are those that give the value nearer to 0.

There is one way of rounding. No operation has a mode or sets a flag, and none raises an exception.

> **Rationale.** Dropping trits is rounding to nearest at the place where the cut is ([§1.3](01-data-types.md#13-overflow-and-wrapping), [foundations §1.9](../docs/foundations/01-balanced-ternary.md)), so the error is at most half a unit there. Cutting to `F54` and then to `F27` gives what cutting to `F27` gives, since the same trits go. Rounding in binary does not have this property.

> **Note.** 1 / 2 is `0.111…` and also `1.TTT…`. The first cut is a little less than 1/2, the second a little more. Only a quotient can have two expansions: sums and products end, and no root is halfway.

> **Note.** Cutting does not always give the nearest number of the format. Just above 3/2 × 3ᵉ the numbers have an exponent more, and the next one is one and a half of the small units away. The bound on the error holds there too.

## 13.3 What is no number

The integers from ∞ upward are kept for results that are no number. ∞ is the integer after that of the largest number.

| Word of `F27` | Meaning |
|---------------|---------|
| `0hDDLLLLLLL` (= 3802338389291) | ∞ |
| the words above it | NaN, "not a number" |
| `0hDDDDDDDDD` (= 3812798742493) | the NaN that operations give |

`F54` has the same in its doubleword. The opposites are −∞ and more NaNs. An operation with a NaN as result MUST give the largest integer of the format.

| Operation | Result |
|-----------|--------|
| any with a NaN | NaN |
| ∞ + ∞ | ∞ |
| ∞ − ∞ | NaN |
| ∞ × *x*, *x* ≠ 0 | ∞ with the sign of the product |
| ∞ × 0 | NaN |
| *x* / 0, *x* ≠ 0 | ∞ with the sign of *x* |
| 0 / 0, ∞ / ∞ | NaN |
| ∞ / *x*, *x* a number | ∞ with the sign of the quotient, and that of ∞ for *x* = 0 |
| *x* / ∞, *x* a number | 0 |
| √∞ | ∞ |
| the root of a number below 0, or of −∞ | NaN |

**A NaN is unordered.** It is not less than, equal to or greater than any value, nor itself.

> **Rationale.** This is the rule of IEEE 754. It is the one place where the order of the integers does not serve.

## 13.4 Registers

There are 27 registers of real numbers, selected by a 3-trit field as the general registers are ([§2.1](02-programmer-model.md)):

| Field | Name |
|------:|------|
| 0 | `f0`, always 0 |
| 1 … 13 | `f1` … `f13` |
| −1 … −13 | `g1` … `g13` |

**Each holds an `F54`.** What is written to `f0` is discarded. An operation whose result is an `F27` cuts it to that format, and the register holds the `F54` of the same value.

> **Note.** So a register needs no mark of what is in it, and an operation may take operands of both formats.

## 13.5 Computation

These instructions have the R format ([§4.3](04-instruction-encoding.md)). Trit t18 is the **format** of the result: 0 for `F54`, with the suffix `.D`, and 1 for `F27`, with the suffix `.W`. T is reserved. Every other field that an instruction does not use MUST be 0, or it raises *illegal-instruction* ([§5.1](05-base-instructions.md)).

| Instruction | Opcode | Operation |
|-------------|--------|-----------|
| `FADD.`*x* `fd, fs1, fs2` | `0hA1` (= 271) | f[fd] ← cut(f[fs1] + f[fs2]) |
| `FSUB.`*x* `fd, fs1, fs2` | `0hA2` (= 272) | f[fd] ← cut(f[fs1] − f[fs2]) |
| `FMUL.`*x* `fd, fs1, fs2` | `0hA3` (= 273) | f[fd] ← cut(f[fs1] × f[fs2]) |
| `FMA.`*x* `fd, fs1, fs2, fs3` | `0hA4` (= 274) | f[fd] ← cut(f[fs1] × f[fs2] + f[fs3]) |
| `FDIV.`*x* `fd, fs1, fs2` | `0hA5` (= 275) | f[fd] ← cut(f[fs1] / f[fs2]) |
| `FSQRT.`*x* `fd, fs1` | `0hA6` (= 276) | f[fd] ← cut(√f[fs1]) |
| `FCMP rd, fs1, fs2` | `0hA7` (= 277) | x[rd] ← the order of f[fs1] and f[fs2] |
| `FTOW rd, fs1` | `0hA8` (= 278) | x[rd] ← f[fs1] as an integer |
| `WTOF.`*x* `fd, rs1` | `0hA9` (= 279) | f[fd] ← cut(x[rs1]) |

- `fd`, `fs1` and `fs2` are in the slots A, B and C. `fs3` is in trits t15–t17, which are 0 in every other instruction but `FTOW`.
- `FMA` cuts once: the product is exact. With ∞ or NaN it follows [§13.3](#133-what-is-no-number), the product first.
- No instruction here raises an exception of its own.

**`FCMP`** gives −1 if the first is less, 0 if they are equal, 1 if the first is greater, and 2 if one is a NaN.

> **Note.** One `B3` against 0 then decides every comparison of C, with the operands swapped for `>` and `>=`. A NaN makes all of them false but `!=`:
>
> | Comparison | Operands | `B3` goes there for |
> |------------|----------|---------------------|
> | `a < b`, `a <= b` | a, b | −1; −1 and 0 |
> | `a > b`, `a >= b` | b, a | −1; −1 and 0 |
> | `a == b`, `a != b` | a, b | 0; −1 and 1, and so 2 |

**`FTOW`** has the rounding modes of `DIV` in t15 ([§5.3](05-base-instructions.md#div-rem)): toward 0 with 0, to nearest with ties toward 0 with 1 (`FTOW.N`), and toward −∞ with T (`FTOW.F`). A value beyond the words gives the nearest word there is, and a NaN gives the largest.

**Examples.** The registers `f1` and `f2` hold 1 and 3. `FDIV.D f3, f1, f2` gives 1/3 exactly. `FDIV.D f3, f2, f2` and `FSQRT.D f3, f1` give 1. If `f4` is −7.5, `FTOW a0, f4` gives −7, and so does `FTOW.N`, while `FTOW.F` gives −8.

## 13.6 Loads and stores

| Instruction | Opcode | Format | Operation |
|-------------|--------|:------:|-----------|
| `FLW fd, imm15(rs1)` | `0hB3` (= 300) | I | f[fd] ← the `F27` at the address |
| `FLD fd, imm15(rs1)` | `0hB6` (= 303) | I | f[fd] ← the `F54` at the address |
| `FSW fs2, imm15(rs1)` | `0hN3` (= −294) | S | the word there ← f[fs2] cut to an `F27` |
| `FSD fs2, imm15(rs1)` | `0hN6` (= −291) | S | the doubleword there ← f[fs2] |

The effective address is wrap27(x[rs1] + imm15). It MUST be a multiple of 3, or the instruction raises *load-address-misaligned* or *store-address-misaligned*. The faults are those of `LW` and `SW` ([§5.7](05-base-instructions.md#57-loads-and-stores), [§8.9](08-virtual-memory.md)).

- `FLD` and `FSD` move the 54 trits as they are, a NaN too. `FLW` of any NaN gives the largest `F54`.
- The two words of a doubleword can lie on two pages. Both are translated, the low one first, before either is checked for access faults, and nothing is read or written if there is an exception. Its address is that of the word, or the tryte, that raised it.
- `FSW` and `FSD` end a reservation as every store does ([§8.11](08-virtual-memory.md#811-atomic-access)).

## 13.7 State

Field `FS` in trit t10 of `mstatus` and `sstatus` ([§7.3](07-privileged.md#mstatus-and-sstatus)) says what the registers of real numbers are worth:

| `FS` | Meaning |
|:----:|---------|
| 0 | off: every instruction of this chapter raises *illegal-instruction* |
| T | on, and unchanged since `FS` was written |
| 1 | on, and changed |

- `FS` is 0 after a reset.
- An instruction that writes a register other than `f0` sets a `FS` of T to 1. One that raises an exception does not.
- With `FS` off the registers keep their values. *illegal-instruction* comes before any other exception of the instruction.

> **Rationale.** An operating system can leave the registers off until a process uses one, and save the 26 doublewords only when they changed. A process without real numbers costs nothing.

## 13.8 Pseudo-instructions (informative)

| Pseudo-instruction | Expansion | Meaning |
|--------------------|-----------|---------|
| `FMV fd, fs` | `FADD.D fd, fs, f0` | move |
| `FNEG fd, fs` | `FSUB.D fd, f0, fs` | the opposite |
| `FCUT fd, fs` | `FADD.W fd, fs, f0` | cut to an `F27` |

The first two are exact, since there is one zero. A NaN becomes the largest `F54`.

## 13.9 Worked example (informative)

The sum of *n* numbers of `F54`. On entry `a0` points to them and `a1` is *n*; on return `f1` holds the sum.

```
sum:    FMV     f1, f0                  ; the sum: 0
loop:   B3      a1, zero, done, done, +1
        FLD     f2, 0(a0)
        FADD.D  f1, f1, f2
        ADDI    a0, a0, 6
        ADDI    a1, a1, -1
        J       loop
done:   RET
```

| Assembly | Word |
|----------|------|
| `FMV f1, f0` | `0h1A1` (= 1000) |
| `FLD f2, 0(a0)` | `0h52B6` (= 100176) |
| `FADD.D f1, f1, f2` | `0h211A1` (= 1083565) |
