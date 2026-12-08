# ADR-0003: Reach POSIX through a Binary-in-Ternary storage model

- **Status:** Proposed
- **Date:** 2026-12-08
- **Affects:** spec chapter 6 (extension "B"), toolchain, ABI, Triune OS

## Context

Triune OS aims to be POSIX-compatible, so that existing C software can be ported to it. That goal collides with ternary hardware in three places:

1. **POSIX requires `CHAR_BIT == 8`** (since POSIX.1-2001). A `char` must be exactly 8 bits.
2. **The C standard requires unsigned arithmetic modulo 2ᴺ**, and defines `&`, `|`, `^`, `<<` and `>>` in terms of binary digits.
3. **The outside world is made of octets:** files, network packets, UTF-8 text, archive and executable formats.

A purely ternary C implementation (for example, `char` = tryte with 19 683 values) would violate (1) and (2) and could not exchange data with (3).

## Decision

Adopt a **Binary-in-Ternary (BiT)** storage model for C and POSIX:

- The C abstract machine on TRIUNE is **binary**. `CHAR_BIT` is 8, and `int` is 32 bits, `long` and `long long` 64 bits, pointers one word.
- Each binary value is **stored in a ternary container** large enough to hold its range: an octet in a tryte, 32-bit values in a word, 64-bit values in a doubleword (see [spec/01 §1.5](../../spec/01-data-types.md#15-binary-data-in-ternary-memory-informative)).
- The compiler keeps values in range by **wrapping explicitly** after operations that can leave it (for example, `WRAPU rd, rs, 32` after an unsigned addition).
- An optional ISA extension **"B"** provides the operations that are expensive to synthesize from ternary arithmetic: `WRAPU`/`WRAPS` (reduce modulo 2ⁿ), and binary `AND`/`OR`/`XOR`/shifts on the binary value held in a register.
- Native ternary types are available as compiler extensions (`__trit`, `__tryte`, `__tword`) for code that wants ternary arithmetic and Kleene logic directly. The kernel and system libraries MAY use them internally.
- An octet stream (a file, a socket) is a sequence of trytes each holding 0 … 255. A tryte holding any other value cannot be written to a byte-oriented device; the OS reports `EINVAL`.

## Alternatives considered

### "POSIX-like": native ternary C, no binary compatibility

`char` = tryte, `int` = word, no modulo-2ᴺ guarantee. Cleanest and most ternary, but it is not C as the standard defines it, so most existing software (coreutils, a libc, a shell) would not run unmodified. The OS would be "inspired by Unix" rather than compatible with it.

### Full binary emulation layer

Run a binary ISA (such as RISC-V) as a guest on TRIUNE. This achieves compatibility by abandoning ternary for all userland code, which defeats the project's purpose.

### Hybrid without hardware support

BiT without extension "B": every binary `AND` becomes a loop over 32 digit extractions. Correct, but one to two orders of magnitude slower. Extension "B" is kept optional so the base ISA stays purely ternary.

## Consequences

- Portable C and POSIX software can be compiled for Triune OS with a conforming compiler.
- Binary code pays a cost: wrapping instructions after arithmetic, and wasted range in containers. Ternary-native code does not.
- The project now has to specify extension "B" (spec chapter 6) and a C ABI.
- Educationally, the boundary between "binary world" and "ternary world" becomes explicit and inspectable, which is a feature: it shows exactly which assumptions of modern software are binary.
