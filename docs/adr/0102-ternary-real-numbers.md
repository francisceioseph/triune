# ADR-0102: Write a real number as one balanced integer, with the exponent on top

- **Status:** Accepted
- **Date:** 2026-12-22
- **Affects:** a new chapter 13 of the specification, [spec §1.6](../../spec/01-data-types.md#16-open-questions), `tisa`, `tref`

## Context

[Spec §1.6](../../spec/01-data-types.md#16-open-questions) leaves open a format for real numbers in balanced ternary. Tri-C has the binary formats of IEEE 754 in software ([ADR-0095](0095-floating-point-in-software.md)), because C programs expect them. This ADR asks what numbers a ternary machine deserves.

A format must say how many trits the exponent takes, how the fields lie in the word, how a result is rounded, and what becomes of results that are no number. [ADR-0103](0103-registers-and-instructions-for-real-numbers.md) has the registers and the instructions, and [ADR-0104](0104-ternary-real-types.md) the types of the languages.

## Decision

**Two formats.**

| | `F27` | `F54` |
|---|------:|------:|
| Size | a word | a doubleword |
| Exponent field, on top | 6 trits | 9 trits |
| Fraction *F*, below | 21 trits | 45 trits |
| Precision, *F* + 1 | 22 trits, 34.9 bits | 46 trits, 72.9 bits |
| Exponents of 3 | −181 … 181 | −4920 … 4919 |
| Largest value | about 10⁸⁶ | about 10²³⁴⁷ |
| Integers held exactly, up to | 15 690 529 804 | 4.4 × 10²¹ |
| Bias *b* | 182 | 4921 |

Both have more precision and more range than the binary format of the same rank: binary32 has 24 bits and 10³⁸, binary64 has 53 bits and 10³⁰⁸. Every 32-bit integer is exact in `F27`, and every 64-bit integer and every word in `F54`. Both fields are whole heptavintimal digits.

**One integer.** A number is an integer *w* = *k* × 3ᶠ + *g*, where *k* is the exponent field and *g* the fraction, both balanced. For *w* > 0:

| *k* | Value |
|-----|-------|
| 0 | *g* × 3^(1 − *b* − *F*) |
| 1 … largest − 1 | (3ᶠ + *g*) × 3^(*k* − *b* − *F*) |

The value of −*w* is the opposite of that of *w*, and 0 is 0. The leading trit of a number is never 0, so it is not stored. For a negative number both *k* and the leading trit are negative. Hence:

- **Negating a number is negating the integer.** There is one zero.
- **The order of the numbers is the order of the integers.** Adding 1 gives the next one, and a comparison needs no fields taken apart.
- Below the least exponent the numbers go on in equal steps to 0, without a gap.

In `F27`, 1 is `0h7S0000000` (= 1903784282946): its exponent field is 182 = `0t1T1T1T`.

**A result is cut.** The exact result keeps *F* + 1 trits from its leading one, or those down to the least place, and the rest is dropped. This gives an error of at most half a unit in the last place of the result.

- Sums, differences and products always end, so none is halfway between two values. A quotient can be, as 1 / 2. Then it goes toward 0, as `DIV.N` does ([ADR-0006](0006-division-rounding-modes.md)).
- Cutting twice gives what cutting once does. A result may pass through a wider format unharmed, which rounding in binary does not allow.
- Cutting is not always rounding to nearest. Just above 3/2 × 3ᵉ the next value is one and a half small units away, and the one below may be nearer. This happens for fewer than one result in 3ᶠ. The error is still within the bound.
- There is one rounding, with no modes and no flags.

**What is no number.** The top of the integers is kept for it:

| Word of `F27` | Meaning |
|---------------|---------|
| `0hDCDDDDDDD` (= 3802338389290) | the largest number |
| `0hDDLLLLLLL` (= 3802338389291) | ∞, the next integer |
| `0hDDDDDDDDD` (= 3812798742493) | NaN, the largest word |

- Every word above ∞ is a NaN, and an operation gives the one above. Their opposites are −∞ and NaNs too.
- A result too large is ∞ with its sign. A number divided by 0 is ∞ with the sign of the number, since 0 has none.
- 0 / 0, ∞ − ∞, 0 × ∞, ∞ / ∞, the root of a negative number, and any operation with a NaN give NaN.
- **A NaN is unordered**, as in IEEE 754: not less than, equal to or greater than any number, nor itself. So `x != x` finds one. This is the one place where the order of the integers does not serve.

`F54` follows the same rules, with the largest doubleword as NaN.

## Alternatives considered

### Five or seven trits of exponent

Five trits give `F27` 36.5 bits, but only 10²⁸, less than binary32. Seven give 10²⁶⁰ and 33.3 bits. Six is the least that covers binary32, and is two heptavintimal digits. For `F54`, eight trits would be enough for binary64, with 74.5 bits. Nine are exactly a tryte.

### The leading trit stored, and an exponent with its own sign

This is the first idea for a balanced machine: two balanced integers side by side, no bias. A third of the words would be waste, with 0 as leading trit. A comparison would need the fields taken apart, because a small positive number would have a negative exponent on top.

### The fraction on top

The sign of the word would be that of the number, but nothing else of the order.

### Rounding to nearest, to even, as IEEE 754

It exists to keep ties from always going one way. Here only a quotient can tie. An even last digit is not a matter of one trit in ternary, but of the sum of all. And cutting twice would no longer be cutting once.

### A NaN above ∞ and equal to itself

It would follow from the order of the integers. A comparison would always have one of three results, which a trit holds, and a list with a NaN could be sorted. The first draft proposed it. The project owner chose the rule of IEEE 754, which programs and programmers know.

### An exception instead of NaN

`DIV` by 0 raises one ([spec §5.3](../../spec/05-base-instructions.md#div-rem)). A long computation is better off with a mark on the one result that failed.

## Consequences

- Negation is exact and has no case apart, and a comparison is that of two integers, but for NaN.
- A comparison has four results, one more than a trit holds. [ADR-0103](0103-registers-and-instructions-for-real-numbers.md) says how it gives them.
- Sorting a list with a NaN in it is not defined, as in C.
- `scripts/ternary_float.py` checks the claims. It takes every pair of numbers of five small formats, and 20 000 random pairs of these two.
- The sum of 10 000 times 0.1 is off by 1.25 × 10⁻⁴ in `F27` and by 9.71 × 10⁻² in binary32, and by 4.4 × 10⁻¹⁶ in `F54` and 1.6 × 10⁻¹⁰ in binary64.
- 0.1 is not exact here either, and neither is 0.5: only fractions over a power of 3 are. Halving a number rounds, and 1 / 3 is exact.
- The gap between numbers grows threefold at each exponent, and not twofold. So the relative error varies more than in binary: from 3.2 × 10⁻¹¹ to 9.6 × 10⁻¹¹ at most in `F27`.
- A binary64 number does not fit `F27`, and becomes another number in `F54`, though going there and back gives it again.
