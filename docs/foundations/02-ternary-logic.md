# 2. Ternary Logic

> **Informative.** This chapter introduces three-valued logic and the tritwise operators that TISA provides in place of binary AND / OR / XOR.

## 2.1 Three truth values

Binary logic has *false* and *true*. Three-valued logic adds a middle value. In balanced ternary the mapping is natural:

| Trit | Truth value |
|:----:|:------------|
| `T` | false |
| `0` | unknown (or "neither") |
| `1` | true |

The best-known three-valued logic is **Kleene's strong logic of indeterminacy** (1938). Its rule: if the answer would be the same whatever the unknown value turned out to be, give that answer; otherwise the result is unknown. SQL's treatment of `NULL` follows the same rules.

## 2.2 The basic operators

With the encoding above, Kleene's operators are plain arithmetic:

| Operator | Kleene meaning | Arithmetic definition |
|----------|----------------|-----------------------|
| NOT *a* | negation | −*a* |
| *a* AND *b* | conjunction | min(*a*, *b*) |
| *a* OR *b* | disjunction | max(*a*, *b*) |

Restricted to `T` and `1`, these are exactly the Boolean NOT, AND and OR.

**MIN (AND)**

| a \ b | `T` | `0` | `1` |
|:-----:|:---:|:---:|:---:|
| `T` | `T` | `T` | `T` |
| `0` | `T` | `0` | `0` |
| `1` | `T` | `0` | `1` |

**MAX (OR)**

| a \ b | `T` | `0` | `1` |
|:-----:|:---:|:---:|:---:|
| `T` | `T` | `0` | `1` |
| `0` | `0` | `0` | `1` |
| `1` | `1` | `1` | `1` |

## 2.3 Operators with no binary counterpart

**Tritwise multiplication (MUL).** The product *a* × *b*. On Boolean inputs it behaves like XNOR (equal → `1`, different → `T`), and any input of `0` gives `0`. It conditionally negates a value: multiplying by a *mask* word of `1`s, `T`s and `0`s keeps, flips or clears each trit independently.

| a \ b | `T` | `0` | `1` |
|:-----:|:---:|:---:|:---:|
| `T` | `1` | `0` | `T` |
| `0` | `0` | `0` | `0` |
| `1` | `T` | `0` | `1` |

**Sum without carry (SUM).** (*a* + *b*) reduced into {T, 0, 1} modulo 3. It is the ternary analogue of XOR, the "half adder" output, and applying it twice with *b* and −*b* restores *a*.

| a \ b | `T` | `0` | `1` |
|:-----:|:---:|:---:|:---:|
| `T` | `1` | `T` | `0` |
| `0` | `T` | `0` | `1` |
| `1` | `0` | `1` | `T` |

**Consensus (CONS).** *a* if *a* = *b*, otherwise `0`. Useful for agreement checks and as the carry function of a ternary adder.

| a \ b | `T` | `0` | `1` |
|:-----:|:---:|:---:|:---:|
| `T` | `T` | `0` | `0` |
| `0` | `0` | `0` | `0` |
| `1` | `0` | `0` | `1` |

## 2.4 Implication: two logics

The table for "*a* implies *b*" depends on which three-valued logic you pick.

- **Kleene:** *a* → *b* = max(−*a*, *b*). Then "unknown implies unknown" is unknown.
- **Łukasiewicz:** *a* → *b* = min(1, 1 − *a* + *b*). Then "unknown implies unknown" is true, so *a* → *a* is always true.

TISA does not provide an implication instruction; both are two instructions long in terms of NEG, MAX, MIN and ADD.

## 2.5 How many operators are there?

A unary ternary function maps 3 inputs to 3 outputs, so there are 3³ = **27** of them. A binary function maps 9 input pairs to 3 outputs: 3⁹ = **19 683**.

19 683 is exactly the number of values in a TRIUNE tryte. **Any binary ternary operator can be encoded as one tryte**, its truth table. A general "apply truth table" instruction is possible and is listed as an open question in the [instruction encoding draft](../../spec/04-instruction-encoding.md#48-open-questions).

## 2.6 Operating on whole words

Like binary AND and OR, TISA's logic instructions are **tritwise**: they apply the operator independently at each of the 27 trit positions. With the encoding of §2.1, a word can serve as 27 three-state flags, for example a mask that says *keep* (`1`), *invert* (`T`) or *clear* (`0`) for each position, applied with a single `TMUL`.

---

Previous: [1. Balanced Ternary Arithmetic](01-balanced-ternary.md) · Next: [3. A Short History of Ternary Computers](03-history.md)
