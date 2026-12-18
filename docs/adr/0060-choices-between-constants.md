# ADR-0060: Let a choice between constants become a ternary value without a cast

- **Status:** Proposed
- **Date:** 2026-12-18
- **Affects:** spec chapter 11, C compiler, TObjC

## Context

An integer constant that fits a ternary type converts to it without a cast ([ADR-0019](0019-tri-c-ternary-operators.md), [ADR-0049](0049-binary-values-become-words.md)), so `__trit t = -1;` is valid. A conditional between two such constants is not a constant: `c ? -1 : 1` has type `int`, and an `int` may not fit a `__trit`. So code had to write `c ? (__trit)-1 : (__trit)1`.

The case is common in TObjC, where a function that compares two values returns a `trit`. The casts protect nothing, since the compiler sees every value the conditional can have.

## Decision

In an assignment, an initialization, an argument or a `return` whose target has a ternary type, a conditional `c ? a : b` whose branches are both integer constants converts **implicitly**, if each constant fits the target. A branch MAY itself be such a conditional, so `i < 0 ? -1 : i > 0 ? 1 : 0` converts to `__trit`.

- A constant that does not fit is an error that names it.
- The constants first convert to the common type of the branches, as in C. So `c ? -1 : 1u` is an error for a `__trit`, since its first branch is 4 294 967 295.
- If one branch is not a constant, the rules of ADR-0049 apply unchanged.
- The type of the conditional itself does not change, nor do the operators: `t + (c ? 1 : -1)`, with a `__trit` `t`, is still a `__tword`.

Spec §11.7 changes to match. TObjC, which compiles to Tri-C, has the same rule for `trit`.

## Alternatives considered

### Give the conditional a ternary type

`c ? -1 : 1` could have type `__trit` everywhere. It would change the meaning of standard C, where it is an `int`.

### Follow the range of any expression

A compiler could also accept `a < b` for a `__trit`, since it is 0 or 1. Which programs are valid would then depend on how far a compiler looks. A choice between constants is a rule that a reader can apply.

### Keep the casts

They add noise where no value can be lost, the reason ADR-0049 gave for removing others.

## Consequences

- `return a.isFolder ? -1 : 1;` works in a function that returns a `trit`.
- Every program that compiled before still compiles, with the same meaning.
- The conversion has one more special case to learn.
