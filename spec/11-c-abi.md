# 11. C Application Binary Interface

**Status:** Draft

This chapter defines how C programs are represented on TRIUNE: the size, alignment and representation of each type, and how functions call each other. Code that follows it can be compiled separately, by different compilers or by hand, and linked together.

TRIUNE's C dialect is **Tri-C**: standard C under the Binary-in-Ternary model of [ADR-0003](../docs/adr/0003-posix-and-binary-interop.md), plus the native ternary types `__trit`, `__tryte` and `__tword`. Code that follows this ABI requires extension "B" ([chapter 6](06-binary-extension.md)).

The data model is decided in [ADR-0015](../docs/adr/0015-c-data-model.md), the calling convention in [ADR-0016](../docs/adr/0016-c-calling-convention.md).

## 11.1 Data types

A `char` is one tryte, so `sizeof` counts trytes. Binary types are stored as octets, least significant first ([§6.2](06-binary-extension.md#62-binary-values)).

| Type | `sizeof` | `_Alignof` | Range | In a register |
|------|---------:|-----------:|-------|---------------|
| `_Bool` | 1 | 1 | 0, 1 | the value |
| `char`, `unsigned char` | 1 | 1 | 0 … 255 | the value |
| `signed char` | 1 | 1 | −128 … 127 | the value |
| `short` | 2 | 2 | −2¹⁵ … 2¹⁵ − 1 | the value |
| `unsigned short` | 2 | 2 | 0 … 2¹⁶ − 1 | the value |
| `int`, `enum` types, `wchar_t` | 4 | 4 | −2³¹ … 2³¹ − 1 | the value |
| `unsigned int` | 4 | 4 | 0 … 2³² − 1 | the value |
| `long`, `long long` | 8 | 8 | −2⁶³ … 2⁶³ − 1 | a pair of 32-bit halves (§11.4) |
| `unsigned long`, `unsigned long long` | 8 | 8 | 0 … 2⁶⁴ − 1 | a pair of 32-bit halves |
| `float` | 4 | 4 | binary32 of IEEE 754 | its bits, 0 … 2³² − 1 |
| `double`, `long double` | 8 | 8 | binary64 of IEEE 754 | its bits, a pair of unsigned halves |
| pointers | 8 | 8 | addresses, ±3 812 798 742 493 | the address (§11.2) |
| `__trit` | 1 | 1 | −1 … 1 | the value |
| `__tryte` | 1 | 1 | −9 841 … 9 841 | the value |
| `__tword` | 3 | 3 | ±3 812 798 742 493 | the value |
| `__tfloat` | 3 | 3 | `F27` ([§13.1](13-ternary-reals.md#131-formats)) | the number, in a register of real numbers (§11.4) |
| `__tdouble` | 6 | 3 | `F54` | the number, in a register of real numbers |

- Plain `char` MUST be unsigned.
- `size_t` MUST be `unsigned int` and `ptrdiff_t` MUST be `int` ([ADR-0050](../docs/adr/0050-32-bit-sizes.md)). `uintptr_t` MUST be `unsigned long` and `intptr_t` MUST be `long`.
- A value held in a register MUST be within the range of its type. Code that computes a value outside it wraps it first, with `WRAPU` or `WRAPS` ([§6.7](06-binary-extension.md#67-wrapping)).
- A string literal without a prefix, or with `u8`, MUST hold the octets of its characters in UTF-8. A `wchar_t` MUST hold the number of a character in Unicode ([ADR-0096](../docs/adr/0096-text-is-utf-8.md)). `L'é'` is 233.
- A `__trit` or `__tryte` is stored as one tryte holding its value, and a `__tword` as a word ([§3.2](03-memory-model.md#32-multi-tryte-values)).
- A `float` or `double` is held and stored as the unsigned integer of its bits: the sign, the exponent and the fraction, from the highest bit down ([ADR-0095](../docs/adr/0095-floating-point-in-software.md)). `1.0` is 1 072 693 248 × 2³² as a `double`, stored as the octets 0, 0, 0, 0, 0, 0, 240, 63.
- An operation on real numbers MUST give the exact result rounded to the nearest value of its type, and to the one with an even last bit if two are as near. An operation that gives a NaN MUST give the one with only the highest bit of its fraction set and no sign: 2 146 959 360 × 2³² as a `double`, 2 143 289 344 as a `float`.
- A real number converts to an integer type by dropping its fraction. If the result is outside `long`, or `unsigned long` for a conversion to that type, it is the nearest value inside, and the largest for a NaN; then it is wrapped to a narrower type.
- A `__tfloat` or `__tdouble` is stored as `FSW` or `FSD` store it, so the low word of a `__tdouble` comes first ([§13.6](13-ternary-reals.md#136-loads-and-stores)). `__tdouble` has the alignment of a word, so it does not change that of a structure of words. In this chapter, a **ternary type** is one of the three integer types `__trit`, `__tryte` and `__tword`; these two are the **ternary real types**, and `float` and `double` the binary ones.

> **Note.** The sizes and alignments of the binary types are those of LP64 platforms, such as Linux on x86-64 or RISC-V, so structures have the same layout there and here. Natural alignment brings no speed on TRIUNE, because octet accesses have no alignment requirement. Only `__tword` must be aligned, because `LW` and `SW` require it.

> **Note.** Reading a `__trit`, `__tryte` or `__tword` object as `unsigned char`s raises *invalid-octet* when a tryte holds a value outside 0 … 255. Library routines that copy arbitrary objects, such as `memcpy` and `memmove`, MUST copy whole trytes with `LT` and `ST`.

## 11.2 Pointers

A pointer is held in a register as its address, one word. In memory it is 8 octets: the address as a signed 64-bit value in two's complement. Since an address lies within ±3 812 798 742 493 and 2⁴² = 4 398 046 511 104, the high half of that value is always within −888 … 887.

- Converting a pointer to `intptr_t` or `uintptr_t` MUST give its address, wrapped to 64 bits for `uintptr_t`.
- Converting an integer to a pointer MUST give the address congruent to the integer modulo 3²⁷, as `wrap27` does ([§5.1](05-base-instructions.md#51-conventions)).
- The null pointer is address 0.

**Example.** The address 19 683 = 76 × 256 + 227 is stored as the octets 227, 76, 0, 0, 0, 0, 0, 0. The address −19 683 is stored as 29, 179, 255, 255, 255, 255, 255, 255: its low half is 2³² − 19 683 = 4 294 947 613 and its high half is −1.

To store the pointer in `a0` at the address in `a1`, and to load it back:

```
SO32   a0, 0(a1)        ; low half: wrapU(a0, 32)
BSHI   t0, a0, −32      ; high half: ⌊a0 / 2³²⌋
SO32   t0, 4(a1)

LO32U  t0, 0(a1)        ; low half
LO32S  t1, 4(a1)        ; high half, signed
BSHI   t1, t1, 32       ; high half × 2³²
ADD    a0, t1, t0
```

## 11.3 Structures and unions

A structure is laid out as in C: members in order, each at the lowest offset that is a multiple of its alignment and follows the previous member. Then:

- The alignment of a structure or union is the **least common multiple** of its members' alignments.
- Its size is rounded up to a multiple of its alignment.
- A union's size is that of its largest member, rounded the same way.

**Bit-fields** may have any binary integer type ([ADR-0094](../docs/adr/0094-the-rest-of-c.md)). The bits of a structure are numbered from 0, eight to a tryte, and in each tryte from the low bit of its octet.

- A bit-field of type *T* and *w* > 0 bits takes the next *w* bits. If these would lie on both sides of a multiple of 8 × `sizeof(T)`, it begins at that multiple.
- After a bit-field, a member that is not one begins at the next tryte that its alignment allows.
- A bit-field without a name takes its bits, but does not count for the alignment of the structure. One of width 0 moves the next bit-field to a multiple of 8 × `sizeof(T)`.
- Writing a bit-field MUST NOT write a tryte that holds none of its bits.

**Example.** `struct { char c; int i; __tword w; }` places `c` at 0, `i` at 4 and `w` at 9, the first multiple of 3 after 8. Its alignment is lcm(1, 4, 3) = 12, and its size is 12.

**Example.** `struct { int a:3; unsigned b:5; int :0; long c:40; }` has `a` in bits 0 – 2 and `b` in bits 3 – 7. The width 0 moves `c` to bits 32 – 71, but these cross bit 64, so `c` takes bits 64 – 103. The alignment is 8 and the size is 16.

> **Rationale.** With power-of-two alignments alone, the least common multiple is the largest member's alignment, as on other platforms. `__tword` adds a factor of 3: a structure holding a `long` and a `__tword` is aligned to 24, so that both members stay aligned wherever the structure is placed.

## 11.4 Registers

| Registers | Names | Role | Preserved across a call |
|-----------|-------|------|:-----------------------:|
| `r0` | `zero` | constant 0 | n/a |
| `p1` | `ra` | return address | no |
| `p2` | `sp` | stack pointer | yes |
| `p3` | `gp` | global pointer, reserved | yes |
| `p4` | `tp` | thread pointer: the address of a record that the environment keeps for each thread, or unspecified if it has no threads | yes |
| `p5`–`p10` | `a0`–`a5` | arguments and return values | no |
| `p11`–`p13` | `t0`–`t2` | temporaries | no |
| `n1`–`n10` | `s0`–`s9` | saved registers | yes |
| `n11`–`n13` | `t3`–`t5` | temporaries | no |

The registers of real numbers ([§13.4](13-ternary-reals.md#134-registers)) hold the ternary real types only:

| Registers | Role | Preserved across a call |
|-----------|------|:-----------------------:|
| `f0` | constant 0 | n/a |
| `f1`–`f6` | arguments; `f1` is the return value | no |
| `f7`–`f13` | temporaries | no |
| `g1`–`g13` | saved registers | yes |

- A function MUST return with `sp`, `s0`–`s9` and `g1`–`g13` as it found them. It MUST NOT change `gp` or `tp`.
- When a function uses a frame pointer, it MUST be `s0`, holding the value `sp` had on entry.
- A 64-bit value in registers is a **pair**: the low half, in 0 … 2³² − 1, in one register and the high half in the next ([§6.11](06-binary-extension.md#611-values-wider-than-32-bits-informative)). The high half is unsigned or signed according to the type.

## 11.5 Calling a function

### Arguments

Arguments are assigned in order, from left to right, to `a0` … `a5`:

- A scalar or pointer takes the next register.
- A 64-bit value takes the next two registers, low half first, with no alignment to an even register. If only `a5` is left, the low half goes in `a5` and the high half is the first stack argument.
- A structure or union of at most 8 octets whose members all have binary types is passed as the unsigned integer formed by its octets, with padding octets taken as 0. It takes one register if it has at most 4 octets, otherwise a pair. Members without a value yet MUST NOT make the call fail: a tryte that holds no octet gives unspecified bits.
- Any other structure or union is copied by the caller, and the copy's address is passed as a pointer. One with a member of a ternary real type is among these.
- A value of a ternary real type takes the next of `f1` … `f6`, which are counted apart from `a0` … `a5`.

Arguments that do not fit in the registers are **stack arguments**. Each takes one word per register it would have taken, holding the value that register would have held, stored as by `SW`. The first stack argument is at the `sp` of the call, the next at `sp + 3`, and so on. A `__tfloat` without a register is a stack argument of one word, as `FSW` stores it, and a `__tdouble` one of two words, as `FSD` does.

**Example.** For `f(int a, long b, char *p, long c, int d)`: `a` is in `a0`, `b` in `a1` (low) and `a2` (high), `p` in `a3`, `c` in `a4` and `a5`, and `d` is the word at `sp`. For `g(__tdouble x, int n, __tfloat y)`, `x` is in `f1`, `n` in `a0` and `y` in `f2`.

### Return values

| Returned type | Where |
|---------------|-------|
| a scalar or pointer | `a0` |
| a 64-bit value | `a0` (low), `a1` (high) |
| a ternary real type | `f1` |
| a structure or union passed in registers (§11.5) | as an argument would be: `a0`, or `a0` and `a1` |
| any other structure or union | in memory provided by the caller |

In the last case the caller passes the address of the memory as a hidden first argument, in `a0`, and the remaining arguments move one register on. The callee returns the same address in `a0`.

### Variadic functions

Variadic arguments are passed like any others, after the promotions of C: a `float` becomes a `double`. There are two exceptions, so that a `va_list` finds every argument in one place:

- A `__tfloat` becomes a `__tdouble`, and a `__tdouble` is passed as its two words, low word first, where a `long` would go ([ADR-0104](../docs/adr/0104-ternary-real-types.md)). (A function without a prototype is not variadic: its argument becomes a `__tdouble` too, and goes to a register of real numbers.)
- If a named argument is a stack argument, every variadic one is.

A variadic function can store `a0` … `a5` in the six words just below its stack arguments. Its arguments are then contiguous words in memory, and a `va_list` can be a pointer that moves through them.

## 11.6 The stack

- The stack grows toward lower addresses.
- `sp` MUST be a multiple of 24 at every call.
- Memory below `sp` MAY be overwritten at any time, for example by an exception handler.

> **Note.** 24 is the least common multiple of 8, the largest alignment of a binary type, and 3, the alignment of `__tword`. The minimal environment starts with `sp` = 19 683 + *S* ([§9.3](09-platform.md#93-reset-state)), which is odd. Start-up code rounds it down to a multiple of 24 before it calls C.

Memory returned by `malloc` MUST also be aligned to 24.

## 11.7 Tri-C extensions

This section defines what Tri-C adds to standard C ([ADR-0019](../docs/adr/0019-tri-c-ternary-operators.md), [ADR-0104](../docs/adr/0104-ternary-real-types.md)).

### Deviation from C11

`_Alignof(__tword)` is 3, although C11 §6.2.8 requires every alignment to be a power of two. Only programs that use the ternary types can observe this. Programs in standard C conform.

### Literals

An integer literal MAY be written in balanced ternary or heptavintimal, with the prefixes `0t` and `0h` of [§1.4](01-data-types.md#14-textual-notation). Such a literal has type `__tword`. For example, `0t1T0` (= 6) and `0h1Z` (= 26).

A literal of a ternary real type is one of these, and its value is the exact one cut to the type ([§13.2](13-ternary-reals.md#132-results)):

| Literal | Type | Value |
|---------|------|-------|
| a decimal floating constant of C with the suffix `t`: `0.1t`, `6.02e23t` | `__tdouble` | 1/10, 602 × 10²¹ |
| the same with the suffix `tf`: `0.1tf` | `__tfloat` | 1/10 |
| balanced ternary with a point, an exponent of 3 after `p`, or both: `0t1.T`, `0t1p-3` | `__tdouble` | 2/3, 1/27 |
| the same with the suffix `f`: `0t1.Tf` | `__tfloat` | 2/3 |

The exponent after `p` is a decimal number. Upper and lower case of the suffix, of `e` and of `p` mean the same.

### Operators

On operands of a ternary type, C's operators have these meanings:

| Operator | Meaning | Instruction |
|----------|---------|-------------|
| `a & b` | tritwise minimum (Kleene AND) | `TMIN` |
| `a \| b` | tritwise maximum (Kleene OR) | `TMAX` |
| `a ^ b` | tritwise sum modulo 3 | `TSUM` |
| `~a` | negation of every trit (Kleene NOT), which is −*a* | `SUB` |
| `a << k`, `a >> k` | multiply by 3ᵏ; divide by 3ᵏ rounding to nearest | `SH` |
| `+`, `-`, `*` | arithmetic, wrapped to the type's width in trits | `ADD`, `SUB`, `MUL` |
| `/`, `%` | division truncating toward zero | `DIV`, `REM` |

The result of an arithmetic operator on a `__tryte` or `__trit` MUST be wrapped to 9 trits or 1 trit: its low trits are kept, as `wrap27` keeps 27.

On operands of a ternary real type, `+`, `-`, `*` and `/` are `FADD`, `FSUB`, `FMUL` and `FDIV` with the result in the format of the common type, and unary `-` is 0 − *a*. The comparisons use `FCMP`: with a NaN only `!=` is true. A NaN is true as a condition, and 0 is false. `++` and `--` add and subtract 1. The other operators do not apply. A compiler MUST NOT join a product and a sum in one `FMA`, whose result can differ.

### Conversions

A conversion between a ternary type and a binary type MUST keep the value when the target type can represent it. Otherwise the result is wrapped: modulo 2ⁿ for an *n*-bit binary type, or to the low trits of a ternary type.

- A value of a binary integer type of at most 32 bits (`_Bool`, the `char` types, `short`, `int`, their unsigned forms and enumerated types) MUST convert to `__tword` implicitly, keeping its value ([ADR-0049](../docs/adr/0049-binary-values-become-words.md)). This applies in an assignment, an initialization, an argument and a `return`. It also applies to an operator with one such operand and one ternary operand, whose common type is then `__tword`, or the wider ternary type if both are ternary.
- Every other conversion between a binary and a ternary type MUST be written as a cast, and a compiler MUST reject an implicit one. This covers a ternary value to a binary type, a `long`, `unsigned long`, `long long` or `unsigned long long` value to a ternary type, and a binary value to `__tryte` or `__trit`. Constants, and choices between constants, are the exceptions below.
- A compiler MUST reject `&`, `|` and `^`, and `&=`, `|=` and `^=`, when one operand is binary and the other ternary, unless the binary one is an integer constant.
- An integer constant whose value the ternary type can represent is converted implicitly.
- In an assignment, an initialization, an argument or a `return` whose target has a ternary type, a conditional `c ? a : b` whose branches are both such constants, or such conditionals themselves, MUST convert implicitly, each constant as by the previous rule ([ADR-0060](../docs/adr/0060-choices-between-constants.md)). A compiler MUST reject it if a constant does not fit. The values of the constants are those they have in the type of the conditional.
- When both operands of an operator are ternary, the narrower converts to the wider type.
- A conversion between a ternary type and `float` or `double` MUST be written as a cast, constants included. From a real number it goes by `long`, whose value is then wrapped.
- A pointer MUST convert to and from `__tword` by a cast, keeping its address, since both are one word ([ADR-0028](../docs/adr/0028-triune-os-kernel.md)). A cast between a pointer and `__trit` or `__tryte` MUST be rejected.
- To a ternary real type, a value of `__trit`, `__tryte` or a binary integer type of at most 32 bits MUST convert implicitly. A `long`, an `unsigned long` or a `__tword` MUST convert implicitly to `__tdouble`, which holds each of them, and needs a cast to `__tfloat`, unless it is an integer constant that this holds. A `__tfloat` MUST convert implicitly to `__tdouble`, and back only by a cast, a constant included.
- With one operand of a ternary real type, the common type is `__tdouble` if either operand is one, and else `__tfloat`; the other operand MUST be one that converts to it implicitly. So `x + n` with a `__tfloat` and a `long` is an error.
- A ternary real value MUST convert to an integer type, binary or ternary, only by a cast, which drops the fraction. To a type of 64 bits, a value outside is the nearest one inside, and a NaN the largest. To any other type the value goes by `__tword`, in the same way (`FTOW`), and is then wrapped.
- A conversion between a ternary real type and `float` or `double` MUST be written as a cast, and an operator MUST NOT have one operand of each. The cast MUST round once, from the exact value: to a ternary real type by cutting, and to a binary one to the nearest, with an even last bit if two are as near. A NaN stays one, and the zero of a ternary type has no sign.
- The right operand of `<<` and `>>` may be binary or ternary, as C does not convert it with the left one.

> **Rationale.** A cast marks each crossing between the binary and the ternary world that can lose a value ([ADR-0003](../docs/adr/0003-posix-and-binary-interop.md)). A 32-bit value always fits a word, so its conversion needs none. Without a cast, `i & t` with an `int` and a `__tword` would silently mean either binary AND or Kleene AND, so that mix stays an error.

### Built-in functions

| Function | Instruction |
|----------|-------------|
| `__builtin_tmin(a, b)` | `TMIN` |
| `__builtin_tmax(a, b)` | `TMAX` |
| `__builtin_tmul(a, b)` | `TMUL` |
| `__builtin_tsum(a, b)` | `TSUM` |
| `__builtin_tcons(a, b)` | `TCONS` |
| `__builtin_thread_pointer()` | `MV` from `tp` |

Each but the last takes two operands of the same ternary type and returns that type. The last returns a `void *` ([§11.4](#114-registers), [ADR-0114](../docs/adr/0114-threads.md)). `TMUL` and `TCONS` have no operator.

Variadic functions use these built-ins ([ADR-0022](../docs/adr/0022-tricc-design.md)). `<stdarg.h>` defines `va_list`, `va_start`, `va_arg`, `va_end` and `va_copy` as these names.

| Built-in | Meaning |
|----------|---------|
| `__builtin_va_list` | the type of a `va_list`: a pointer to the next argument word |
| `__builtin_va_start(ap, last)` | sets `ap` to the first variadic argument; `last` is the last named parameter |
| `__builtin_va_arg(ap, type)` | reads the next argument as `type`, and moves `ap` past the words it takes |
| `__builtin_va_end(ap)` | ends the use of `ap` |
| `__builtin_va_copy(dest, src)` | sets `dest` to the position of `src` |

Each argument read by `__builtin_va_arg` takes as many words as the registers it would take (§11.5), so `ap` moves by 3 trytes per register.

### Predefined macros

| Macro | Value |
|-------|-------|
| `__triune__` | 1 |
| `__tric__` | 1 |
| `__LP64__` | 1 |
| `__CHAR_UNSIGNED__` | 1 |
| `__SIZEOF_SHORT__`, `__SIZEOF_INT__`, `__SIZEOF_LONG__`, `__SIZEOF_LONG_LONG__`, `__SIZEOF_POINTER__`, `__SIZEOF_SIZE_T__`, `__SIZEOF_PTRDIFF_T__` | 2, 4, 8, 8, 8, 4, 4 |

## 11.8 Open questions

- Thread-local variables, which a compiler would place by `tp`, and the use of `gp`.
