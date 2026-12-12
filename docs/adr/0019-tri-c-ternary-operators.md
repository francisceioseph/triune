# ADR-0019: Give Tri-C's ternary types the C operators and `0t`/`0h` literals

- **Status:** Accepted; its rule on mixing binary and ternary values is superseded by [ADR-0049](0049-binary-values-become-words.md)
- **Date:** 2026-12-09
- **Affects:** spec chapter 11, C compiler

## Context

Tri-C has three native ternary types: `__trit`, `__tryte` and `__tword` ([ADR-0003](0003-posix-and-binary-interop.md), [ADR-0015](0015-c-data-model.md)). Spec [§11.8](../../spec/11-c-abi.md#118-open-questions) left open how a program writes ternary constants and applies ternary logic to these types. The base instruction set already has the operations: tritwise `TMIN`, `TMAX`, `TMUL`, `TSUM` and `TCONS` ([§5.5](../../spec/05-base-instructions.md#55-tritwise-logic)), and the ternary shift `SH` ([§5.6](../../spec/05-base-instructions.md#56-shifts)). The compiler also needs macros by which code can detect TRIUNE and Tri-C.

## Decision

Tri-C adds **no new operators**. On operands of a ternary type, existing C operators take ternary meanings:

| Operator | Meaning on ternary types | Instruction |
|----------|--------------------------|-------------|
| `a & b` | tritwise minimum (Kleene AND) | `TMIN` |
| `a \| b` | tritwise maximum (Kleene OR) | `TMAX` |
| `a ^ b` | tritwise sum modulo 3 | `TSUM` |
| `~a` | negation of every trit (Kleene NOT), which is −*a* | `SUB` |
| `a << k`, `a >> k` | ternary shift: × 3ᵏ, or ÷ 3ᵏ rounded to nearest | `SH` |
| `+`, `-`, `*` | arithmetic, wrapped to the type's width in trits | `ADD`, `SUB`, `MUL` |
| `/`, `%` | division truncating toward zero, as in C | `DIV`, `REM` |

- Integer literals may be written in **balanced ternary** (`0t1T0`) or **heptavintimal** (`0h1Z`), with the notation of spec [§1.4](../../spec/01-data-types.md#14-textual-notation). Such a literal has type `__tword`.
- Converting between a ternary and a binary type keeps the value when the target can represent it. Otherwise the result wraps to the target's range, modulo 2ⁿ for a binary type and to its low trits for a ternary type.
- An operator whose operands mix a binary and a ternary type is an **error**, and so is an implicit conversion between the two kinds (in an assignment, an argument or a `return`). The program must write a cast. An integer constant whose value the ternary type can represent is the exception. When both operands are ternary, the narrower converts to the wider. The right operand of `<<` and `>>` may be of either kind, as in C.
- Every tritwise operation is also available as a built-in function: `__builtin_tmin`, `__builtin_tmax`, `__builtin_tmul`, `__builtin_tsum` and `__builtin_tcons`. `TMUL` and `TCONS`, which have no operator, are reached only this way.
- `tricc` predefines `__triune__` and `__tric__` as 1, and the common LP64 macros portable code tests: `__LP64__`, `__CHAR_UNSIGNED__` and the `__SIZEOF_*__` family.

## Alternatives considered

### Built-in functions only

Functions such as `__kmin(a, b)` would leave C's grammar untouched. But ternary code would read as a chain of calls, and it would hide that `&` on a ternary value is a single instruction, just as `&` on a binary value is.

### Leave the question open until `tricc` compiles binary C

This would postpone the decision, but the lexer and the type checker are easier to write once the rules are known.

## Consequences

- Ternary code reads like ordinary C: `k = a & b` is Kleene AND when `a` and `b` are ternary.
- The same operator means different things on binary and ternary types. Readers must know the operands' types, as they already must for `/` on integers and floating point.
- `^` is addition modulo 3, as binary `^` is addition modulo 2. `TMUL`, which resembles XNOR, has no operator.
- Every crossing between binary and ternary values is a visible cast, the boundary [ADR-0003](0003-posix-and-binary-interop.md) wants explicit. Code that mixes the two kinds is more verbose.
