# ADR-0002: Use a 9-trit tryte and a 27-trit word

- **Status:** Accepted
- **Date:** 2026-12-08
- **Affects:** spec chapters 1–4, TVM, toolchain, ABI

## Context

We must choose the smallest addressable unit (the **tryte**) and the natural register/address width (the **word**). Constraints:

1. A tryte should hold one binary octet (0 … 255), so that C's `char` and byte-oriented I/O have a natural home.
2. A word should hold a 32-bit binary integer, so that C's `int` and `unsigned int` fit.
3. The address space should be large enough for a modern OS with virtual memory.
4. Sizes that are powers of 3 make field splits, alignment and page sizes regular.

## Decision

- **Tryte = 9 trits** (3²). Range ±9 841.
- **Word = 27 trits** (3³) = 3 trytes. Range ±3.8 × 10¹².
- **Doubleword = 54 trits** = 6 trytes, for multiply-high results. (64-bit binary values are pairs of 32-bit halves; see [ADR-0010](0010-64-bit-values-as-32-bit-pairs.md).)

## Alternatives considered

### 6-trit tryte (Setun's choice), 18- or 24-trit word

A 6-trit tryte (729 values) holds an octet, but 6 is not a power of 3, so a word of 3 trytes is 18 trits (±1.9 × 10⁸), too small for 32-bit values and for a useful address space. Four trytes (24 trits) fixes the range but breaks the "everything is a power of 3" regularity.

### 9-trit tryte, 81-trit word

Generous, but wasteful: no realistic program needs a ±2 × 10³⁸ address space, and an 81-trit word makes every register, instruction and cache line three times larger.

### 9-trit tryte, 18-trit word

Two trytes per word. ±1.9 × 10⁸ cannot hold `uint32_t`, and the address space (≈ 387 M trytes) is too small for virtual memory with a kernel/user split.

## Consequences

- Tryte, word and register-field widths are 3², 3³ and 3¹: every split in the encoding is a power of 3.
- 27 registers selected by a 3-trit field (see [spec/02](../../spec/02-programmer-model.md)).
- A tryte wastes most of its range when it carries an octet (255 of 19 683 values). That is the price of binary compatibility; native ternary text encodings could use the full range later.
- A 27-trit value fits in a 64-bit host integer (|v| < 2⁴²), which makes emulation fast ([ADR-0004](0004-emulator-value-representation.md)).
