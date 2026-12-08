# ADR-0007: Use one shift instruction with a signed amount

- **Status:** Accepted
- **Date:** 2026-12-08
- **Affects:** spec chapter 5, C compiler, TVM

## Context

Binary ISAs typically have three shifts: left, logical right (fill with 0) and arithmetic right (replicate the sign bit). In balanced ternary there is no sign trit to replicate: filling with `0` trits is correct for both positive and negative values. That leaves left and right, which differ only in direction.

## Decision

TISA has one shift, `SH rd, rs1, rs2` (and `SHI` with an immediate). A **positive amount shifts left, a negative amount shifts right**. Amounts with magnitude 27 or more produce 0.

A right shift by *n* rounds to nearest, identical to `DIV.N` by 3ⁿ.

## Alternatives considered

### Separate SHL and SHR

Familiar from binary ISAs and slightly easier for a reader to recognize. It spends two opcodes and two immediate opcodes on what is one operation in balanced ternary, and it needs a rule for negative amounts anyway.

### Use only the low trits of the amount (like RISC-V's low 5 bits)

Makes shifts by "large" amounts wrap around, a well-known source of C undefined-behavior bugs. Saturating to 0 is the mathematically correct result.

## Consequences

- Code that shifts by a computed amount in either direction (for example, normalizing a number) needs no branch.
- The assembler can provide `SHL`/`SHR` pseudo-instructions for readability, with `SHR` negating the amount.
- C's `<<` and `>>` on binary types are *not* these instructions: they belong to extension "B" ([ADR-0003](0003-posix-and-binary-interop.md)).
