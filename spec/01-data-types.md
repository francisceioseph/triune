# 1. Data Types and Notation

**Status:** Draft

## 1.1 Trit

A **trit** is the elementary unit of TRIUNE information. It holds exactly one of three values: −1, 0, +1. Its symbols are `T`, `0` and `1`.

All TISA integer values are encoded in **balanced ternary**: a value of *n* trits t0 … t(n−1) denotes

> value = Σ tᵢ × 3ⁱ, for i = 0 … n−1

There is no separate signed and unsigned interpretation at the architectural level. Every trit pattern denotes exactly one integer, and every integer within range has exactly one pattern.

## 1.2 Fundamental types

| Type | Trits | Trytes | Range (± (3ⁿ − 1)/2) | Distinct values |
|------|------:|-------:|----------------------|----------------:|
| trit | 1 | n/a | −1 … +1 | 3 |
| **tryte** | 9 | 1 | −9 841 … +9 841 | 19 683 |
| **word** | 27 | 3 | −3 812 798 742 493 … +3 812 798 742 493 | 3²⁷ ≈ 7.63 × 10¹² |
| **doubleword** | 54 | 6 | approx. ±2.91 × 10²⁵ | 3⁵⁴ ≈ 5.81 × 10²⁵ |

- The **tryte** is the smallest addressable unit of memory.
- The **word** is the width of general-purpose registers, addresses and instructions.
- The **doubleword** exists for multiply-high results (the high and low words of a product).

The rationale for these sizes is recorded in [ADR-0002](../docs/adr/0002-tryte-and-word-size.md).

## 1.3 Overflow and wrapping

When an operation's exact result does not fit its destination of *n* trits, the result is **wrapped**: reduced modulo 3ⁿ into the balanced range.

> wrapₙ(v) = the unique w with −(3ⁿ − 1)/2 ≤ w ≤ (3ⁿ − 1)/2 and w ≡ v (mod 3ⁿ)

> **Note.** Wrapping is exactly what a hardware adder does when it discards the carry out of the most significant trit. `wrap27` is used throughout the instruction semantics.

Whether an instruction also *reports* overflow is defined per instruction in chapter 5.

## 1.4 Textual notation

These conventions are REQUIRED for TRIUNE tools (assemblers, disassemblers, debuggers) and are used throughout the specification.

### Balanced-ternary literals

Prefix `0t`, digits `T`, `0`, `1`, most significant first. Underscores MAY separate groups and are ignored: `0t1T0_10T_001`.

### Heptavintimal notation

Writing a 27-trit word as 27 symbols is unwieldy. Base 27 (**heptavintimal**) plays the role hexadecimal plays for binary: each heptavintimal digit is exactly **3 trits**, so a tryte is 3 digits and a word is 9.

Balanced heptavintimal digits range over −13 … +13 and use the prefix `0h`:

| Value | Digit | | Value | Digit |
|------:|:-----:|-|------:|:-----:|
| 0 | `0` | | | |
| 1 | `1` | | −1 | `Z` |
| 2 | `2` | | −2 | `Y` |
| 3 | `3` | | −3 | `X` |
| 4 | `4` | | −4 | `W` |
| 5 | `5` | | −5 | `V` |
| 6 | `6` | | −6 | `U` |
| 7 | `7` | | −7 | `S` |
| 8 | `8` | | −8 | `R` |
| 9 | `9` | | −9 | `Q` |
| 10 | `A` | | −10 | `P` |
| 11 | `B` | | −11 | `N` |
| 12 | `C` | | −12 | `M` |
| 13 | `D` | | −13 | `L` |

Positive digits continue the hexadecimal pattern. Negative digits count backward from the end of the alphabet, **skipping `T`** (reserved for the trit −1) and **`O`** (easily confused with zero). Tools MUST accept digits in either case and SHOULD print upper case.

**Example.** 25 = `0t10T1` → padded to 6 trits: `001` `0T1` → digits 1 and −2 → **`0h1Y`** (1 × 27 − 2 = 25).

> **Rationale.** Negation in heptavintimal is not a single-symbol operation (unlike in trits), so the encoding was chosen for readability rather than for symmetry. This table is an open question until TISA 1.0; see [open questions](#16-open-questions).

### Decimal

Unprefixed numbers are decimal and MAY carry a leading `-` or `+`.

## 1.5 Binary data in ternary memory (informative)

TISA itself knows only balanced-ternary integers. Software that must handle binary data (C's `unsigned` types, octet streams, network protocols) uses the **Binary-in-Ternary (BiT)** model of [ADR-0003](../docs/adr/0003-posix-and-binary-interop.md):

| Where | How a binary value is held |
|-------|----------------------------|
| In a register | As its integer value: an unsigned 8-bit 200 is the integer 200, a signed 8-bit −56 is −56. A word holds up to 41 bits unsigned. |
| In memory | As **octets**, one per tryte, each holding 0 … 255, least significant first. A 32-bit value occupies 4 trytes. |
| Wider than 32 bits | As two 32-bit halves. |

Extension "B" ([chapter 6](06-binary-extension.md)) defines this model normatively and provides the instructions that convert between octets in memory and values in registers.

## 1.6 Open questions

- Is a 16-bit-in-tryte packing worth supporting (it would need 11 trits)?
- Final heptavintimal digit set.
- Floating point: a balanced-ternary format (no sign trit, round-to-nearest by truncation) is attractive but is deferred to a future extension.
