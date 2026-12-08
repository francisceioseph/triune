# ADR-0001: Use balanced ternary as the number system

- **Status:** Accepted
- **Date:** 2026-12-08
- **Affects:** everything

## Context

TRIUNE is a ternary computer. A base-3 machine can use **unbalanced** digits {0, 1, 2} or **balanced** digits {−1, 0, +1}. This choice shapes arithmetic, logic, the instruction set and the compiler.

## Decision

All TISA integers are balanced-ternary. There is no unsigned integer type at the architectural level.

## Alternatives considered

### Unbalanced ternary {0, 1, 2}

Closer to how binary works, so easier to explain by analogy. But it needs a separate representation for negative numbers (a ternary "three's complement"), reintroduces an asymmetric range and a sign test, and loses the properties that make a ternary machine interesting.

### Both, selected per instruction

Rejected as complexity without educational or practical payoff.

## Consequences

- **Positive:** symmetric ranges; negation is tritwise inversion; truncation rounds to nearest; comparisons and branches can be three-way; Kleene logic maps onto min/max. See [foundations](../foundations/01-balanced-ternary.md).
- **Negative:** no native unsigned arithmetic. Software that assumes binary unsigned behavior (most of C and POSIX) needs a compatibility model; see [ADR-0003](0003-posix-and-binary-interop.md).
- **Negative:** right shifts round to nearest rather than toward −∞ or zero, so division rounding must be specified explicitly.
