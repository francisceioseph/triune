# ADR-0015: Use an LP64 data model with unsigned `char` and natural alignment for C

- **Status:** Accepted; its rule for `size_t` and `ptrdiff_t` is superseded by [ADR-0050](0050-32-bit-sizes.md)
- **Date:** 2026-12-09
- **Affects:** spec chapters 6 and 11, C compiler, libc, Triune OS

## Context

[ADR-0003](0003-posix-and-binary-interop.md) makes the C abstract machine on TRIUNE binary. It fixes `CHAR_BIT` = 8, a 32-bit `int` and 64-bit `long` and `long long`. It leaves the rest of the data model to the C ABI:

- the size and object representation of pointers, which need 43 bits as signed binary values (spec [§6.14](../../spec/06-binary-extension.md#614-open-questions));
- the widths of `size_t`, `ptrdiff_t` and `intptr_t`;
- whether plain `char` is signed;
- the alignment of each type, and so the layout of structures;
- the size and alignment of the native ternary types `__trit`, `__tryte` and `__tword`.

TRIUNE's C dialect is called **Tri-C**. It is standard C under the BiT model, plus the ternary types as extensions. Its goal is to run as much existing C as possible unchanged.

## Decision

Tri-C uses the **LP64** data model of 64-bit Unix systems:

| Type | `sizeof` | `_Alignof` |
|------|---------:|-----------:|
| `_Bool`, `char`, `signed char`, `unsigned char` | 1 | 1 |
| `short` | 2 | 2 |
| `int`, `enum` types, `wchar_t` | 4 | 4 |
| `long`, `long long`, pointers | 8 | 8 |
| `size_t`, `uintptr_t` | as `unsigned long` | |
| `ptrdiff_t`, `intptr_t` | as `long` | |
| `__trit`, `__tryte` | 1 | 1 |
| `__tword` | 3 | 3 |

- Plain `char` is **unsigned**.
- A **pointer** is held in a register as its address, one word. In memory it is 8 octets: the address as a signed 64-bit two's-complement value. Converting a pointer to `intptr_t` gives the address; converting an integer to a pointer keeps its value modulo 3²⁷, as `wrap27` does.
- Binary types have **natural alignment**: their size, as on other LP64 platforms.
- A structure or union is aligned to the least common multiple of its members' alignments. The stack pointer at a call, and memory returned by `malloc`, are aligned to 24, the least common multiple of 8 and 3.
- Floating-point types are not supported until TRIUNE has a floating-point extension.

## Alternatives considered

### 6-octet pointers

Six octets are the least that hold 43 bits. But no standard integer type is 6 octets wide, so `intptr_t` would have to be wider than a pointer, and much code assumes pointers of 4 or 8 octets.

### A pointer stored as a native word

Three trytes holding the raw address would be the fastest to load and store. But those trytes are not octets. Copying a pointer as `unsigned char`s, as `memcpy` and serialization code do, would raise *invalid-octet*, breaking the BiT model at its most common operation.

### 32-bit `size_t` and `ptrdiff_t`

A 32-bit `size_t` fits one register, so code that handles sizes and indices would avoid 64-bit pair arithmetic ([ADR-0010](0010-64-bit-values-as-32-bit-pairs.md)). But it mixes LP64 pointers with ILP32 sizes, a combination no common platform uses, and it limits objects to 4 GiB.

### Signed `char`

x86 platforms use a signed `char`, and some old code depends on it. But memory stores octets as 0 … 255 ([ADR-0008](0008-octet-per-tryte-binary-storage.md)), so `LO8U` loads an unsigned `char` with no further work, while a signed `char` would need `LO8S`. ARM and RISC-V platforms also use an unsigned `char`.

### Alignment 1 for every binary type

Octet loads and stores have no alignment requirement ([§6.9](../../spec/06-binary-extension.md#69-octet-loads-and-stores)), so binary types could be unaligned. Structures would have no padding. But their layouts would then differ from every other LP64 platform. That breaks code that writes structures to files or the network, and code that assumes `_Alignof(int)` is 4.

## Consequences

- Portable C code finds the sizes and layouts it expects from Linux on x86-64 or RISC-V.
- `long`, `size_t` and pointer arithmetic on sizes cost 64-bit pair operations. A pointer itself fits one register.
- Natural alignment buys no speed on TRIUNE: it is kept only for layout compatibility, and costs some padding.
- Spec chapter 11 defines this model normatively, and spec §6.14 no longer lists the pointer question.
- C11 §6.2.8 requires every alignment to be a power of two, and `_Alignof(__tword)` is 3. Tri-C keeps this deviation: only programs that use the ternary extension types can observe it, and it lets the compiler use `LW` and `SW` for every `__tword`. Making `__tword` 4 trytes aligned to 4 would not help, because a multiple of 4 need not be a multiple of 3. Leaving it unaligned would force three `LT` loads for each access.
- Reading a ternary object as `unsigned char`s raises *invalid-octet*. Library routines that copy arbitrary objects (`memcpy`, `memmove`) copy whole trytes with the base `LT`/`ST` instructions.
