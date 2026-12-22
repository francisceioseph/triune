# ADR-0095: Give Tri-C the binary floating point of IEEE 754, in software

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** [spec §11.1](../../spec/11-c-abi.md#111-data-types), [§11.5](../../spec/11-c-abi.md#115-calling-a-function), [§11.7](../../spec/11-c-abi.md#117-tri-c-extensions), `tricc`, `tobjc`, the C library

## Context

Tri-C had no floating point ([ADR-0022](0022-tricc-design.md)), and most programs written elsewhere use it. The [roadmap](../architecture/roadmap.md#m26-c-and-text-for-the-world) asks two questions apart: how programs in C get the numbers they expect, and what numbers a ternary machine deserves. This ADR answers the first.

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

**Formats.** `float` is binary32 and `double` is binary64 of IEEE 754. A `long double` is a `double`. In a register they are the integers of their bits: a `float` as an `unsigned int`, a `double` as an `unsigned long`, in a pair. So files, messages, structures and unions hold what they hold on Linux, and the calling convention needs no new rule.

**Arithmetic** is a set of functions in Tri-C, `tricc/runtime/float.c`, which the compiler calls for each operator. A program that uses none of them does not have them, and the kernel is one.

- Each result is the exact one, rounded to nearest, ties to even. Subnormal numbers are numbers like the others.
- There are no other roundings and no exception flags, so there is no `<fenv.h>`.
- There is one NaN. C cannot tell NaNs apart but by their bits, and a single one makes results the same everywhere.
- An operator on two `float`s is done on `double`s and rounded again. A `double` has more than twice the bits of a `float`, plus two, and then rounding twice gives what rounding once does, for `+`, `-`, `*` and `/`.
- The compiler computes constants with the host's hardware, which follows the same rules.

**Mixing with ternary values** needs a cast, as every conversion that can lose a value does ([spec §11.7](../../spec/11-c-abi.md#conversions)).

**`<math.h>`** has every function of C11. The functions carry a pair of `double`s where one would lose digits, and take their tables and polynomials from `scripts/math_tables.py`, which computes them with 200 bits. Errors set `errno`.

**Digits are exact.** `printf` writes, and `strtod` reads, by exact arithmetic in base 10⁹. So 17 digits always give the same number back, and `%.60f` is right to its last digit.

**In TObjC** `float` and `double` are the types of C. A string describes one by the fewest digits from 15 to 17 that give it back, or from 6 to 9 for a `float`.

## Alternatives considered

### A ternary format

Balanced ternary suits floating point: rounding to nearest is dropping digits, and no sign is needed. A format of 27 or 54 trits with its own instructions would be faster by far than any software. It would be a new extension of TISA, with a chapter of its own, and types with names of their own, as `__tword` has. C programs expect the binary formats, down to the octets they write to files, so the ternary one could not take their place. It is an open question of [spec §11.8](../../spec/11-c-abi.md#118-open-questions), and this decision does not stand in its way.

### Instructions for the binary formats

They would make programs faster, but put the least ternary part of a computer into its instruction set, and into every implementation of it. The Binary-in-Ternary extension helps where binary data is everywhere. Floating point is not, in this system.

### The routines in assembly

An existing library, such as SoftFloat, or routines in TAS, could be faster. The routines in Tri-C are 400 lines that can be read next to the standard. They use what the machine is good at: a word holds 41 bits and a sign, so the sums of 32-bit halves need no care for a carry, and a division finds 8 bits at a time.

### Several NaNs

IEEE 754 lets a NaN carry a payload from operand to result. No program here reads one.

## Consequences

- An addition of two `double`s takes about 190 instructions with the call, a multiplication 270, a division 520, and a comparison 60. A shift of a 64-bit value by a constant is now done in place, which helps other programs too.
- On three million pairs of operands, among them the hard cases, every operator and conversion gives the bits that an x86-64 processor gives. The test `tricc/tests/float.rs` repeats this with 3000 pairs.
- On 20 000 arguments for each function, compared with 250-bit arithmetic: `sqrt`, `log`, `log2`, `log10`, `log1p`, `atan2`, `hypot`, `cbrt`, `acosh` and `atanh` were off by at most 0.501 units in the last place, `exp`, `pow` and `cosh` by 0.506, `sin`, `cos`, `tan`, `sinh`, `tanh`, `expm1` and `tgamma` by less than 0.9, `erf` by 1.1, `erfc` by 1.9 and `lgamma` by 2.5 above 0. Below 0, `lgamma` loses digits near its zeros.
- `fma`, `fmod`, `remainder` and the functions that round agree with those of glibc on 100 million random arguments, but for the sign of a `remainder` of 0: it is that of the dividend, as C asks, and in glibc not always. Ten million numbers written by `printf` or read by `strtod` agree too, but for one known difference: `%#.2G` of 99.8 is `1.0E+02` here, with the two digits that C asks for.
- The programs that made these comparisons are not in the repository.
- Missing: `_Complex`, `<tgmath.h>`, the Bessel functions of POSIX.
