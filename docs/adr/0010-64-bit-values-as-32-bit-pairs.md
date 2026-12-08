# ADR-0010: Hold 64-bit binary values as pairs of 32-bit halves

- **Status:** Accepted
- **Date:** 2026-12-08
- **Affects:** spec chapters 1 and 6, C ABI, C compiler

## Context

[ADR-0003](0003-posix-and-binary-interop.md) makes C's `long` and `long long` 64 bits wide. A 27-trit word holds unsigned binary values of at most 41 bits, because 2⁴¹ = 2 199 023 255 552 fits within ±3 812 798 742 493 and 2⁴² = 4 398 046 511 104 does not. So a 64-bit value cannot live in one register.

## Decision

- A 64-bit value *v* is held as two 32-bit halves: *v* = hi × 2³² + lo, with lo in 0 … 2³² − 1 and hi signed or unsigned according to the type.
- In registers it occupies two registers. In memory it is 8 octets, lo first ([ADR-0008](0008-octet-per-tryte-binary-storage.md)).
- Extension "B" provides what pair arithmetic needs: `BSHI` extracts the carry of an addition, `BMULU` and `BMULH` give the low and high halves of a 32 × 32-bit product. 64-bit division is a library routine.

This is how 32-bit binary ISAs, such as RV32, handle 64-bit values.

## Alternatives considered

### The full value as a 54-trit doubleword

Hold *v* as one balanced number in a register pair: *v* = hi × 3²⁷ + lo. Addition and comparison become pair operations on ternary halves. But every binary operation (`AND`, a shift, a wrap modulo 2⁶⁴) must then convert between a 54-trit number and its bits, which would need a 54-trit binary unit in hardware and a long instruction sequence in software. Memory would still store octets ([ADR-0008](0008-octet-per-tryte-binary-storage.md)), so loading a value would also need a conversion.

### 41-bit `long`

Make `long` as wide as a word allows. That is not a type C or POSIX software expects. `int64_t` would still have to be emulated.

## Consequences

- 64-bit code is about as fast as on a 32-bit binary machine: an addition takes six instructions, a comparison two branches.
- No instruction needs a width above 32, so width codes above 32 stay reserved.
- Spec §1.5 no longer describes 64-bit values as doublewords.
- The C ABI must still decide how pointers (43 bits as signed binary values) are converted to and from `intptr_t`.
