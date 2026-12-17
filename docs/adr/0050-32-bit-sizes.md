# ADR-0050: Make `size_t` and `ptrdiff_t` 32 bits wide

- **Status:** Accepted
- **Date:** 2026-12-12
- **Affects:** spec chapter 11, C compiler, libc, Triune OS

## Context

[ADR-0015](0015-c-data-model.md) chose LP64 and made `size_t` an `unsigned long` and `ptrdiff_t` a `long`. A 64-bit value is held as a pair of 32-bit halves ([ADR-0010](0010-64-bit-values-as-32-bit-pairs.md)), so every size is a pair:
- an addition or comparison of sizes takes several instructions;
- a division, a remainder or a shift of a size calls a routine (`__udivdi3`, `__lshrdi3` and the others), which loops over the bits.

ADR-0015 considered a 32-bit `size_t` and rejected it. No common platform pairs LP64 pointers with 32-bit sizes, and objects would be limited to 4 GiB.

Since then, the C library, the TObjC runtime and the userland have been written over these types. Every `strlen`, `memcpy`, `malloc` size, `read` count and `fread` call pays for the pairs, and nothing in the source shows the cost.

The limit is not a real one on TRIUNE. A process of Triune OS has 3¹⁸ = 387 420 489 trytes between `USER_BASE` and the top of its stack, less than 2³¹ = 2 147 483 648. So no object in it can need a size or a difference of 32 bits or more.

## Decision

| Type | Was | Now |
|---|---|---|
| `size_t` | `unsigned long` | `unsigned int` |
| `ptrdiff_t` | `long` | `int` |
| `ssize_t` (Triune OS) | `long` | `int` |
| `uintptr_t`, `intptr_t` | `unsigned long`, `long` | unchanged: they must hold a pointer |
| `long`, pointers | 8 octets | unchanged: the model stays LP64 |

- `sizeof` and `_Alignof` have type `unsigned int`, and the difference of two pointers has type `int`.
- `SIZE_MAX` is `UINT32_MAX`; `PTRDIFF_MIN` and `PTRDIFF_MAX` are those of `int32_t`.
- `__SIZEOF_SIZE_T__` is 4, and `__SIZEOF_PTRDIFF_T__` (new) is 4.
- `printf` accepts the length `z` for `size_t` and `ssize_t`.
- The system calls do not change: every argument is already a word ([os/interface.md](../../os/interface.md)).

ADR-0015 is superseded in its rule for `size_t` and `ptrdiff_t`; the rest of it stands. Spec §11.1 changes to match.

## Alternatives considered

### Keep 64-bit sizes and warn

`tricc` would warn at each 64-bit division, remainder or shift, and the libraries would be rewritten by hand to avoid them. The cost of additions and comparisons would stay. Every new program would meet the same warnings.

### Make `size_t` a `__tword`

A word holds every address and costs one instruction per operation. But C requires `size_t` to be an unsigned binary integer type: it wraps modulo 2ⁿ, and `%zu` and portable code rely on that. A ternary `size_t` would break that code.

## Consequences

- The instructions of a few shell sessions (the `measure` tool in `os/tests/measure.rs`; work only, beyond boot and exit):

  | Session | Before | After | Change |
  |---|---:|---:|---:|
  | an empty line | 155 879 | 144 708 | −7% |
  | `ls /bin \| wc -l` | 7 231 113 | 6 701 144 | −7% |
  | `ls -l /bin` | 10 089 769 | 8 605 238 | −15% |
  | `ls -l` into a file, then `sort` it | 15 846 529 | 13 783 384 | −13% |
  | a `for` of ten `echo`s | 16 823 215 | 15 579 848 | −7% |

  Boot and exit went from 5 379 606 to 5 124 657 instructions. Much of the remaining cost is in the TObjC runtime, which still counts in `long` (a later step of M12 addresses it).
- A program cannot have an object of 2³¹ octets or more. No Triune OS process can.
- Code ported from LP64 platforms that stores a `size_t` in a `long`, or the other way, still compiles: the conversions between binary integer types are C's.
- Structures with `size_t` fields shrink. None crosses the system call interface.
