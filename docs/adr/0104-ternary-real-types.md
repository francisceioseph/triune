# ADR-0104: Add `__tfloat` and `__tdouble` to Tri-C and TObjC

- **Status:** Accepted
- **Date:** 2026-12-22
- **Affects:** [spec §11.1](../../spec/11-c-abi.md#111-data-types), [§11.5](../../spec/11-c-abi.md#115-calling-a-function), [§11.7](../../spec/11-c-abi.md#117-tri-c-extensions), `tricc`, `tobjc`, `tas`, the C library

## Context

The owner decided that `float` and `double` stay binary, and that the ternary formats get types of their own beside them. This ADR names the types and says how they mix with the others, over the formats of [ADR-0102](0102-ternary-real-numbers.md).

## Decision

| Type | Format | Size | Alignment |
|------|--------|-----:|----------:|
| `__tfloat` | `F27` | 3 | 3 |
| `__tdouble` | `F54` | 6 | 3 |

**Calls.** An argument of either type takes the next of `f1` … `f6`, apart from the count of `a0` … `a5`, and a result is in `f1`. `f1` … `f13` belong to the caller, and a function returns with `g1` … `g13` as it found them. An argument with no register left is on the stack, in the one or two words of its format. A variadic argument is a `__tdouble` and goes as two words where a `long` would, so that a `va_list` stays a pointer.

**Literals.** `0.1t` is a `__tdouble` and `0.1tf` a `__tfloat`, as `0.1` and `0.1f` are for the binary types. A ternary literal may have a point, and an exponent of 3 after `p`: `0t1.T` is 2/3, and `0t1p-3` is 1/27. Without a suffix it is a `__tdouble`.

**Operators.** `+ - * /`, the comparisons, `!`, `&&`, `||` and `?:` work as for `double`, also with a NaN. In TObjC `<=>` works on them too, and gives 0 if one is a NaN, as it does for `double`. An operator on two `__tfloat`s gives a `__tfloat`. The compiler never joins a product and a sum into an `FMA`: a program asks for one by a function.

**Conversions.**

| From | To | |
|------|----|---|
| integers of up to 32 bits | `__tfloat`, `__tdouble` | implicit, exact |
| `long` and `__tword` | `__tdouble` | implicit, exact |
| `long` and `__tword` | `__tfloat` | a cast |
| `__tfloat` | `__tdouble` | implicit, exact |
| `__tdouble` | `__tfloat` | a cast |
| a ternary real | any integer | a cast, toward 0 |
| `float`, `double` | a ternary real, and back | a cast |

A conversion that can lose a value is written, as elsewhere in Tri-C. So `x + 0.1` with a `__tfloat` and a `double` is an error, and not a guess about which kind of number is meant.

**Text.** The C library has `<tmath.h>`, with functions that write a number in decimal and in ternary and read it back, exactly rounded, the root and the `FMA`, and `tisnan`. A `__tfloat` is given back by 12 decimal digits, and a `__tdouble` by 23. `printf` has no conversion for them, as it has none for `__tword`. In TObjC a string describes a number by the fewest digits that give it back.

**Not now:** sines, logarithms and the rest of `<math.h>` for these types. They need polynomials of their own, and can follow when a program asks.

## Alternatives considered

### `double` as a ternary type by an option of the compiler

Programs from elsewhere read the bits of a `double`, and so do the files they write.

### Implicit conversions between binary and ternary reals

Neither holds the values of the other: 0.5 is exact in one and 1/3 in the other. Each silent crossing would round.

### Letters of their own for `printf`

A format that other compilers and libraries do not know is a surprise in C. TObjC, where programs of this system are written, needs no format at all.

### Only `__tfloat`

It would be simpler, and enough for the screen. But 10 decimal digits are fewer than the 15 of a `double`, so the ternary side would lose every comparison that matters.

## Consequences

- The demo of M32 can compare the two families: the same sum in `float`, `double`, `__tfloat` and `__tdouble`, with the error and the instructions of each.
- `tricc` has two more types in each phase. Constants are computed exactly by the compiler, with the code that `tisa` has for the instructions.
- A program that uses one of the types needs extension "F".
- `setjmp` keeps 13 doublewords more, and `tricc` assigns registers of two kinds.
- C++, and tools that read C, do not know the suffixes.
