# ADR-0049: Let a binary value of at most 32 bits become a `__tword` without a cast

- **Status:** Accepted
- **Date:** 2026-12-12
- **Affects:** spec chapter 11, C compiler, TObjC

## Context

[ADR-0019](0019-tri-c-ternary-operators.md) made every crossing between a binary and a ternary value a cast. The cast was meant to keep the boundary of [ADR-0003](0003-posix-and-binary-interop.md) visible.

The userland of M10 showed what that rule costs. Kernel, libc and runtime code that counts in words needs a cast in many places:

- A comparison has type `int`, so a function that returns `__tword` must write `return (__tword)(a < b);`.
- `c ? i : w`, with an `int` and a `__tword` branch, is an error. Code writes an `if` instead.
- An `int` index added to a word, or stored into one, needs a cast.

These casts protect nothing. A binary integer of at most 32 bits always fits a word: |*v*| < 2³² < (3²⁷ − 1) / 2 = 3 812 798 742 493. In a register, an `int` already *is* its value in a word ([ADR-0009](0009-width-free-binary-operations.md)), so the conversion costs no instruction.

Only some crossings can go wrong:

- A word to a binary type can lose the value.
- A `long` to a word can lose the value.
- `&`, `|` and `^` mean bitwise AND, OR and XOR on binary operands, but Kleene minimum, maximum and sum on ternary ones. A mix does not say which is meant.

## Decision

A **binary integer value of at most 32 bits** converts to `__tword` **implicitly**. These are `_Bool`, the `char` types, `short`, `int`, their unsigned forms, and the enumerated types. The conversion keeps the value.

| Where | Rule |
|---|---|
| An operator with one ternary operand and one such binary operand (arithmetic, comparison, `?:`) | The binary operand converts. The common type is `__tword`, or the wider ternary type if both are ternary. |
| An assignment, initialization, argument or `return` whose target is `__tword` | Converts implicitly |
| A target of `__tryte` or `__trit` | Still needs a cast, since the value may not fit. A constant that fits still converts, as before. |
| A `long`, `unsigned long` or `long long` value to a ternary type | Still needs a cast |
| A ternary value to any binary type | Still needs a cast |
| `&`, `\|` and `^` (and `&=`, `\|=` and `^=`) with one binary and one ternary operand | Still an error. The message says to cast to `(__tword)` for the tritwise operation or to `(int)` for the bitwise one. An integer constant still converts to the ternary type. |
| `<<` and `>>` | Unchanged: the right operand may be of either kind |

The result of a comparison, of `!`, of `&&` and of `||` stays `int`. With this rule, it enters a `__tword` without a cast. Spec §11.7 changes to match. ADR-0019's rule on mixing is superseded in part; its other decisions stand.

## Alternatives considered

### Conversions both ways, as C does between `int` and `long`

A word to `int` would also be implicit, wrapped as the cast wraps today. This would remove more casts, but a large word would lose its value without a word in the source. That is the boundary ADR-0003 wants visible.

### Both ways, with a warning

A word to `int` would be implicit, with a warning unless the value is a constant that fits. The warning would come up so often in the kernel that people would stop reading it.

### Keep ADR-0019 as it is

This keeps every cast. Those that cannot lose a value add noise and do not make the boundary any clearer.

## Consequences

- Code that mixes `int` and `__tword` reads as ordinary C: `return a < b;`, `c ? i : w`, `w += i`.
- The casts that remain mark the crossings that can lose a value, or that pick between bitwise and tritwise logic. A reader learns more from each one.
- Old code still compiles, since every rule that changed now accepts more programs. The redundant casts in the runtime and the C library are removed.
- `tricc`'s unit tests of the old rule are reversed. `tests/programs.rs` checks the new conversions end to end.
