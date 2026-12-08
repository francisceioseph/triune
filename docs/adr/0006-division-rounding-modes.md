# ADR-0006: Provide three division rounding modes, selected by the fn field

- **Status:** Accepted
- **Date:** 2026-12-08
- **Affects:** spec chapter 5, C compiler, TVM

## Context

Integer division must round when the quotient is not exact. Languages disagree on how: C, C++, Java and Rust truncate toward zero; Python, Haskell (`div`) and Ruby round toward −∞. Balanced ternary adds a third natural candidate: rounding to nearest, which is what discarding low trits does ([foundations §1.9](../foundations/01-balanced-ternary.md#19-shifting-and-rounding)).

Spec chapter 4 listed this as an open question. Division by zero must also be defined.

## Decision

- `DIV` and `REM` carry a **rounding mode in trit t15** of `fn`: `0` truncate, `1` nearest, `T` floor. The `0` default is C's behavior, so the common case needs no suffix.
- In nearest mode, **ties round toward zero**. This keeps the operation symmetric: *q*(−*a*, *b*) = −*q*(*a*, *b*).
- *q* and *r* always satisfy *a* = *q* × *b* + *r* in every mode.
- **Division by zero raises an exception** (*integer-divide-by-zero*).

## Alternatives considered

### Truncation only

Smallest design, and enough for C. But floor division is what most other languages need, and synthesizing it costs several instructions per division (compare, branch, adjust).

### Nearest only, as the "natural ternary" choice

Elegant, but it is the mode no mainstream language uses, so every C division would need a fix-up.

### Ties to even

Avoids statistical bias when rounding many values, as in IEEE floating point. Integer division with ties only happens with even divisors, and symmetry under negation is easier to teach and to test.

### Return a defined value on division by zero (as RISC-V does)

Avoids a trap path in hardware. But TISA already traps on misalignment, an emulator has no pipeline to protect, and a trap makes the bug visible where it happens.

## Consequences

- C compilers use the default mode; runtimes for Python-like languages use `.F`; numeric code can use `.N`.
- The remaining 11 trits of `fn` stay reserved and MUST be zero.
- Division never overflows, because the balanced range is symmetric (no equivalent of `INT_MIN / −1`).
