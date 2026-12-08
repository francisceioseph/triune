# ADR-0009: Define binary logic and shifts on integers, without a bit width

- **Status:** Accepted
- **Date:** 2026-12-08
- **Affects:** spec chapter 6, C compiler, TVM

## Context

Extension "B" must provide binary `AND`, `OR`, `XOR` and shifts on binary values held in ternary registers as their integer value ([ADR-0008](0008-octet-per-tryte-binary-storage.md)). C uses these operations on unsigned and signed types of 8, 16, 32 and 64 bits.

One option is to give every operation a width *n* and reduce its operands modulo 2ⁿ first. The other is to define the operations on the integers themselves.

## Decision

- `BAND`, `BOR`, `BXOR` and `BSH` take **no width**. They treat an integer as an infinite two's-complement bit string, where bitᵢ(*v*) = ⌊*v* / 2ⁱ⌋ mod 2. This is the definition Python uses for its integers.
- `BSH` takes a **signed amount**, as the base `SH` does ([ADR-0007](0007-signed-shift-amount.md)). A left shift multiplies by 2ᵏ, and a right shift is ⌊*v* / 2ᵏ⌋.
- Only operations whose result can leave the range of their binary type carry a width: `WRAPU`/`WRAPS`, `BMULU`/`BMULS` and `BMULH`.
- The width is a **width code** *w* in the `fn` field: *w* = *n* for unsigned, *w* = −*n* for signed, with 1 ≤ *n* ≤ 32. Other values are reserved.

## Alternatives considered

### A width on every operation

`BAND rd, rs1, rs2, n` reduces both operands modulo 2ⁿ before operating. It is explicit, but the width is redundant: if the operands are already *n*-bit values, as a compiler guarantees, the result is an *n*-bit value without any reduction. It would also double the number of variants, since signed and unsigned results differ.

### Separate logical and arithmetic right shifts

Binary ISAs need both because a register holds a bit pattern, not a number. Here an unsigned value is never negative, so ⌊*v* / 2ᵏ⌋ already is the logical shift for it and the arithmetic shift for a signed value.

### A width-free left shift for C's `<<`

A left shift that wraps only modulo 3²⁷ cannot implement C's unsigned `x << k`: `x × 2ᵏ` can exceed the word, and wrapping modulo 3²⁷ and then modulo 2ⁿ gives a wrong result because 3²⁷ is not a multiple of 2ⁿ. This is why `BSH` does not try to be C's `<<` on its own. A compiler first masks the operand with `WRAPU` to *n* − *k* bits, after which the left shift is exact. The same problem forces a width on multiplication (`BMULU`).

## Consequences

- Three logic instructions and one shift, each with an immediate form, cover every C type.
- Signed immediates become natural masks: `BXORI rd, rs, −1` is bitwise NOT.
- A constant left shift of an unsigned value costs two instructions (`WRAPU` then `BSHI`). A variable one costs three or four.
- The semantics are easy to test: TVM's reference model can compare against Python's `&`, `|`, `^`, `<<` and `>>`.
