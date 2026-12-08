# ADR-0004: Represent ternary values as binary integers inside TVM

- **Status:** Accepted
- **Date:** 2026-12-08
- **Affects:** TVM (does not affect the specification)

## Context

TVM emulates a ternary machine on binary hosts. It must choose how to store trits, trytes and words in host memory. The obvious representation, an array of trits or two bits per trit, makes every addition a digit-by-digit loop.

## Decision

TVM stores every word as its **integer value** in a signed 64-bit host integer (`int64_t` / `i64`). Since |v| ≤ (3²⁷ − 1)/2 < 2⁴², every word fits with room to spare, and so do sums and differences of two words.

- **Arithmetic** (`ADD`, `SUB`, `CMP`, `B3`, address calculation) uses host arithmetic followed by `wrap27`.
- **Multiplication** of two words can reach 2⁸⁴, so it uses a 128-bit intermediate (`__int128` / `i128`).
- **Tritwise operations and shifts** decompose values into trits, operate, and recompose. Lookup tables over 3- or 9-trit chunks keep this fast.
- **Memory** stores one tryte per `int16_t` (|tryte| ≤ 9 841 < 2¹⁵).
- **Instruction decode** extracts fields arithmetically (division and balanced remainder by powers of 3). A decoded-instruction cache avoids repeating this.

## Alternatives considered

### Two bits per trit (packed binary-coded ternary)

Natural for tritwise logic, but arithmetic needs carry propagation in software. Arithmetic is far more frequent than tritwise logic in real programs.

### Array of trits (one byte per trit)

Easiest to read and debug, slowest by far, and uses 27 bytes per word. Suitable for a teaching "reference model", not for running an OS.

## Consequences

- TVM should run at speeds comparable to other interpretive emulators.
- The trit-level structure is invisible in TVM's internal state, so the debugger must convert values to `0t` / `0h` notation for display.
- A separate, deliberately slow **reference implementation** operating trit by trit is worth writing as a test oracle and teaching tool.
