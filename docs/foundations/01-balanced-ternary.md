# 1. Balanced Ternary Arithmetic

> **Informative.** This chapter teaches the number system TRIUNE is built on. It assumes you know how binary and decimal positional notation work, and nothing else.

## 1.1 Three digits, centered on zero

Ordinary ternary uses the digits 0, 1 and 2. **Balanced** ternary uses −1, 0 and +1, so the digits are symmetric around zero.

A balanced-ternary digit is a **trit**. Writing "−1" inside a number is awkward, so the convention is:

| Trit value | Symbol |
|-----------:|:------:|
| −1 | `T` |
|  0 | `0` |
| +1 | `1` |

`T` is short for "minus one". Some texts use `−`, `0`, `+` or `N`, `Z`, `P` instead.

As in any positional system, the trit at position *i* is weighted by 3ⁱ:

```
  0t 1 T 0 1
     │ │ │ └─  1 × 3⁰ =  1
     │ │ └───  0 × 3¹ =  0
     │ └───── −1 × 3² = −9
     └───────  1 × 3³ = 27
                       ────
                        19
```

The `0t` prefix marks a balanced-ternary literal, like `0x` for hexadecimal.

## 1.2 Counting

| Decimal | Balanced ternary | Check |
|--------:|-----------------:|:------|
| −5 | `T11` | −9 + 3 + 1 |
| −4 | `TT` | −3 − 1 |
| −3 | `T0` | −3 |
| −2 | `T1` | −3 + 1 |
| −1 | `T` | −1 |
| 0 | `0` | |
| 1 | `1` | 1 |
| 2 | `1T` | 3 − 1 |
| 3 | `10` | 3 |
| 4 | `11` | 3 + 1 |
| 5 | `1TT` | 9 − 3 − 1 |
| 6 | `1T0` | 9 − 3 |
| 7 | `1T1` | 9 − 3 + 1 |
| 8 | `10T` | 9 − 1 |
| 9 | `100` | 9 |
| 10 | `101` | 9 + 1 |
| 11 | `11T` | 9 + 3 − 1 |
| 12 | `110` | 9 + 3 |
| 13 | `111` | 9 + 3 + 1 |

Look at the negative rows. **−5 is 5 with every trit flipped** (`1TT` ↔ `T11`). That is no coincidence; see §1.5.

## 1.3 Range

With *n* trits, the largest value is `111…1`, which is (3ⁿ − 1)/2. The smallest is its negation. The range is therefore perfectly symmetric:

| Trits | Values | Range |
|------:|-------:|:------|
| 1 | 3 | −1 … +1 |
| 3 | 27 | −13 … +13 |
| 6 | 729 | −364 … +364 |
| 9 (one TRIUNE *tryte*) | 19 683 | −9 841 … +9 841 |
| 27 (one TRIUNE *word*) | 7 625 597 484 987 | −3 812 798 742 493 … +3 812 798 742 493 |

Compare this with binary two's complement, where 8 bits give −128 … +127. That range is lopsided, so −(−128) overflows. Balanced ternary has no such corner case.

## 1.4 Converting from decimal

Divide repeatedly by 3, as you would for ordinary ternary, but turn every remainder of **2** into **−1** and carry one into the next division:

```
r ← n mod 3        (always 0, 1 or 2)
if r = 2:  trit ← T,  n ← (n + 1) / 3
else:      trit ← r,  n ← (n − r) / 3
repeat until n = 0; trits come out least-significant first
```

**Example: 25.**

| n | n mod 3 | Trit | Next n |
|--:|--------:|:----:|-------:|
| 25 | 1 | `1` | 8 |
| 8 | 2 | `T` | 3 |
| 3 | 0 | `0` | 1 |
| 1 | 1 | `1` | 0 |

Read upward: **25 = `0t10T1`** (27 − 3 + 1 = 25 ✓).

The algorithm also works for negative *n* if "mod" always returns a non-negative remainder (Euclidean modulo). In practice it is easier to convert |n| and then negate.

## 1.5 Negation

To negate a balanced-ternary number, **swap every `1` with `T`** and leave the `0`s alone.

```
 25 = 0t 1 0 T 1
−25 = 0t T 0 1 T      (−27 + 3 − 1 = −25 ✓)
```

It works because each trit's contribution simply changes sign. A consequence: **there is no separate sign bit**, and the sign of a number is the sign of its most significant non-zero trit.

## 1.6 Comparison

To compare two numbers of equal width, scan from the most significant trit; the first position where they differ decides. One comparison yields one of **three** results, less, equal or greater, and that result is itself a trit. TISA uses this for its [three-way branch](../../spec/04-instruction-encoding.md).

## 1.7 Addition

Adding two trits and an incoming carry gives a sum *s* between −3 and +3. Write it back as one result trit plus an outgoing carry:

| s = a + b + c | Result trit | Carry out |
|--------------:|:-----------:|:---------:|
| −3 | `0` | `T` |
| −2 | `1` | `T` |
| −1 | `T` | `0` |
|  0 | `0` | `0` |
| +1 | `1` | `0` |
| +2 | `T` | `1` |
| +3 | `0` | `1` |

In every row, *s* = result + 3 × carry.

**Example: 5 + 7 = 12.**

```
  carry    T
           1 T T     ( 5)
        +  1 T 1     ( 7)
        ───────
           1 1 0     (12 ✓)
```

- Position 0: T + 1 = 0 → result `0`, carry `0`.
- Position 1: T + T = −2 → result `1`, carry `T`.
- Position 2: 1 + 1 + T = 1 → result `1`, carry `0`.

**Subtraction** is addition of the negation: a − b = a + (−b), and negation is free (§1.5). There is no "borrow" logic separate from carry.

## 1.8 Multiplication

Multiplying two trits never produces a carry: the product of values in {−1, 0, 1} is again in {−1, 0, 1}. So every partial product is the multiplicand, its negation, or zero, shifted into place. Long multiplication needs no partial-product table.

**Example: 5 × 7 = 35.** The multiplier 7 = `0t1T1`:

| Multiplier trit | Position | Partial product | Value |
|:---------------:|---------:|:----------------|------:|
| `1` | 0 | `1TT` (5) | 5 |
| `T` | 1 | `T11` shifted one place → `T110` | −15 |
| `1` | 2 | `1TT` shifted two places → `1TT00` | 45 |
| | | **Sum** | **35** |

35 = `0t110T` (27 + 9 + 0 − 1 ✓).

## 1.9 Shifting and rounding

- **Shifting left** by *k* trits multiplies by 3ᵏ exactly (barring overflow).
- **Shifting right** by *k* trits divides by 3ᵏ and **rounds to the nearest integer**.

The second property is unusual. Dropping the low trits throws away a quantity whose magnitude is at most half a unit of the remaining least-significant position. Truncation therefore *is* rounding to nearest.

```
0t1 1   =  4  →  shift right 1  →  0t1 =  1      (4 / 3 = 1.33 → 1)
0t1 T   =  2  →  shift right 1  →  0t1 =  1      (2 / 3 = 0.67 → 1)
0t T 1  = −2  →  shift right 1  →  0tT = −1      (−0.67 → −1)
```

In binary, an arithmetic right shift rounds toward −∞, and compilers add instructions to get C's round-toward-zero division. A balanced-ternary shift gives round-to-nearest for free, and neither of the other two. TISA's division instructions therefore have to state their rounding mode explicitly.

The same holds for fractions. Writing trits after a "ternary point" (`0t1.T` = 1 − ⅓ = ⅔), truncation always gives the nearest representable value. Halfway cases are ambiguous: ½ is both `0t0.111…` and `0t1.TTT…`, just as 1 = 0.999… in decimal.

## 1.10 Why three?

A classic argument is **radix economy**. Representing numbers up to *N* in base *b* takes about log_b *N* digits, and each digit needs hardware that distinguishes *b* states. If cost is proportional to *b* × (number of digits), it is proportional to *b* / ln *b*, which is minimized at *b* = e ≈ 2.718.

| Base | b / ln b |
|-----:|---------:|
| 2 | 2.885 |
| **3** | **2.731** |
| 4 | 2.885 |
| 10 | 4.343 |

Three is the integer closest to the optimum. The argument assumes that a three-state device costs 1.5 times a two-state one, which real transistors do not obey, so it is a nice observation rather than a proof. The practical case for balanced ternary is the set of properties above: symmetric range, free negation, rounding by truncation and three-way comparison.

## Exercises

1. Convert 100 and −100 to balanced ternary.
2. Compute `0t1T0T` + `0t11` by hand using the carry table, then check in decimal.
3. Why can't a 27-trit word represent +3 812 798 742 494?
4. Shift `0t11T1` (= 34) right by two trits. Which integer do you get, and is it the nearest to 34 / 9?

<details>
<summary>Answers</summary>

1. 100 = `0t11T01` (81 + 27 − 9 + 0 + 1); −100 = `0tTT10T`.
2. `0t1T0T` = 27 − 9 − 1 = 17; `0t11` = 4; the sum is 21 = `0t1T10` (27 − 9 + 3).
3. Its largest value is (3²⁷ − 1)/2 = 3 812 798 742 493.
4. Dropping the two low trits leaves `0t11` = 4; 34 / 9 ≈ 3.78, whose nearest integer is 4 ✓.

</details>

---

Next: [2. Ternary Logic](02-ternary-logic.md)
