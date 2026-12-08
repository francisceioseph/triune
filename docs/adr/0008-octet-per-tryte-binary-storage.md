# ADR-0008: Store binary data in memory as one octet per tryte

- **Status:** Accepted
- **Date:** 2026-12-08
- **Affects:** spec chapters 1 and 6, C ABI, C compiler, Triune OS

## Context

[ADR-0003](0003-posix-and-binary-interop.md) chose a Binary-in-Ternary (BiT) model for C: `CHAR_BIT` is 8, `char` is one tryte, and `int` is 32 bits. Its first draft placed each binary value in the smallest ternary container whose range is large enough: a 32-bit `int` in a 3-tryte word.

C does not allow that. The C standard (C11 §6.2.6.1) requires:

1. every object to occupy a whole number of `char`s, its `sizeof`;
2. the object to hold its value in `sizeof × CHAR_BIT` bits, so a 32-bit `int` needs `sizeof(int)` ≥ 4;
3. every object to be readable and copyable as an array of `unsigned char` (its *object representation*), each element holding 0 … 255.

A 32-bit value in a 3-tryte word fails (2): `sizeof(int)` would be 3, which holds only 24 bits. It also fails (3): the trytes of a ternary word hold values outside 0 … 255, so reading them as `unsigned char` loses information, and a byte-by-byte `memcpy` would corrupt the value.

## Decision

- In memory, binary data is a sequence of **octets**, one per tryte. An octet is a tryte holding 0 … 255.
- An *n*-octet value is stored **little-endian**, least significant octet at the lowest address. A signed value is stored as its value modulo 256ⁿ (two's complement).
- In registers, binary values are held as their integer value ([spec §6.2](../../spec/06-binary-extension.md#62-binary-values)).
- Extension "B" provides octet loads (`LO8U` … `LO32S`) and stores (`SO8`, `SO16`, `SO32`) that convert between the two. A load that reads a tryte outside 0 … 255 raises a new exception, *invalid-octet*.
- Octet accesses have no alignment requirement.

## Alternatives considered

### Keep the container model and give up C conformance

`sizeof(int)` = 3 with `int` in a word. Loads and stores are single base instructions, and memory is used more densely. But `memcpy`, unions, `fwrite` of a structure and every serialization routine that walks an object byte by byte would break. That contradicts the POSIX goal of ADR-0003.

### Containers padded to whole octets

Store a 32-bit `int` in 4 trytes, but as a ternary word plus one padding tryte. `sizeof(int)` becomes 4, but the object representation is still not made of octets, so requirement (3) still fails.

### Wrap silently on invalid octets

Make `LO8U` reduce a bad tryte modulo 256 instead of trapping. This removes a hardware check, but it hides the bug of reading ternary data as binary. TISA already traps on misalignment and division by zero for the same reason.

### Require natural alignment for octet accesses

Binary ISAs usually align a 4-octet value to a multiple of 4. TRIUNE memory is organized in 3-tryte words, so a multiple-of-4 address has no hardware meaning, and a 4-octet access spans two words whatever its alignment. The C ABI can still choose to align values for performance.

## Consequences

- C on TRIUNE is conforming: `sizeof(int)` = 4, `sizeof(long)` = 8, and every object can be inspected as octets.
- Binary data in memory is identical in content to the same data on a binary machine. File and network I/O need no conversion beyond copying octets to trytes.
- Binary data uses 9 trits to hold 8 bits. A tryte could hold about 14.3 bits, so about 44 % of the capacity of binary data in memory is unused. Ternary-native types (`__tryte`, `__tword`) do not pay this cost.
- A 32-bit load is one `LO32U`, but it touches 4 trytes across two words.
- Spec §1.5 and ADR-0003 are revised to describe this model.
