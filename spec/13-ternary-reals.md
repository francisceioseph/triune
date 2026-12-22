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
