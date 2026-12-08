# 6. Binary Interoperability Extension ("B")

**Status:** Draft

This chapter defines the optional extension **"B"**. It lets TRIUNE run software written for binary machines, in particular C and POSIX software ([ADR-0003](../docs/adr/0003-posix-and-binary-interop.md)), by giving binary values a precise place in ternary registers and memory and by providing the binary operations that are expensive to build from ternary arithmetic.

Instruction formats are defined in [chapter 4](04-instruction-encoding.md). The conventions of [§5.1](05-base-instructions.md#51-conventions) apply unchanged.

## 6.1 Conformance

Extension "B" is OPTIONAL. An implementation that does not provide it MUST raise *illegal-instruction* for every opcode in §6.4. An implementation that provides it MUST provide all of it.

TVM implements extension "B".

## 6.2 Binary values

### In registers

A binary value is held in a register **as its integer value**, in balanced ternary like any other integer:

| Binary type | Range of the value | Fits a word because |
|-------------|--------------------|---------------------|
| *n*-bit unsigned | 0 … 2ⁿ − 1 | 2ⁿ − 1 < 3 812 798 742 493 for *n* ≤ 41 |
| *n*-bit signed | −2ⁿ⁻¹ … 2ⁿ⁻¹ − 1 | 2ⁿ⁻¹ ≤ 3 812 798 742 493 for *n* ≤ 42 |

There is no separate bit pattern: the unsigned 8-bit value 200 and the signed 8-bit value −56 are simply the integers 200 and −56. Instructions of this extension define the binary operations on these integers (§6.3). Values wider than 32 bits are held as pairs of 32-bit halves (§6.11).

> **Note.** Because the value itself is stored, the base instructions already handle much of binary arithmetic. `ADD`, `SUB` and `CMP` work on binary values of either signedness, and `DIV`/`REM` in truncate mode are exactly C's `/` and `%`. Unsigned comparison needs no special instruction, because an unsigned value is a non-negative integer.

### In memory

In memory, binary data is a sequence of **octets**. An octet is a tryte that holds a value in 0 … 255. An *n*-octet binary value is stored in *n* consecutive trytes, least significant octet at the lowest address:

> stored value = o₀ + o₁ × 256 + … + oₙ₋₁ × 256ⁿ⁻¹, where oᵢ = M[ea + i]

A signed value is stored as its two's-complement octets: its value modulo 256ⁿ.

> **Rationale.** C requires every object to be a whole number of `char`s, and lets a program read any object as an array of `unsigned char` (C11 §6.2.6.1). With `char` as one tryte and `CHAR_BIT` = 8, a 32-bit `int` must therefore occupy 4 trytes, each holding one octet. Storing it as a 3-tryte word would make `sizeof(int)` = 3, too small for 32 bits. See [ADR-0008](../docs/adr/0008-octet-per-tryte-binary-storage.md).

Octets have no alignment requirement.

## 6.3 Conventions

### Two's-complement view of an integer

The binary operations treat an integer *v* as an **infinite two's-complement** bit string, the view Python uses for its integers:

> bitᵢ(*v*) = ⌊*v* / 2ⁱ⌋ mod 2, for *i* ≥ 0

A non-negative *v* has finitely many 1 bits. A negative *v* has finitely many 0 bits: −1 is all ones, and −8 is all ones except bits 0, 1 and 2. Every integer has exactly one such string, so no width is needed to define `AND`, `OR`, `XOR` or a shift.

| Helper | Meaning |
|--------|---------|
| `bitwise(f, a, b)` | the integer *c* with bitᵢ(*c*) = *f*(bitᵢ(*a*), bitᵢ(*b*)) for every *i* ≥ 0 |
| `wrapU(v, n)` | *v* mod 2ⁿ, in 0 … 2ⁿ − 1 (Euclidean modulus) |
| `wrapS(v, n)` | the unique *w* in −2ⁿ⁻¹ … 2ⁿ⁻¹ − 1 with *w* ≡ *v* (mod 2ⁿ) |
| `oct(a)` | the value of the tryte at address `wrap27(a)`; raises *invalid-octet* if it is outside 0 … 255 |

> **Note.** If *a* and *b* are both in −2ᵏ … 2ᵏ − 1, so is `bitwise(f, a, b)` for any *f*. Operating on two *n*-bit values, signed or unsigned, therefore yields an *n*-bit value of the same kind, with no wrapping needed.

### Width code

Instructions that need a width carry a **width code** *w* in the `fn` field (t15–t26), read as a 12-trit balanced integer:

| *w* | Meaning | Assembly |
|-----|---------|----------|
| 1 … 32 | unsigned, *n* = *w* bits | `WRAPU rd, rs1, n`; `BMULU rd, rs1, rs2, n` |
| −32 … −1 | signed, *n* = −*w* bits | `WRAPS rd, rs1, n`; `BMULS rd, rs1, rs2, n` |
| any other value | reserved: raises *illegal-instruction* | |

For example, `WRAPU a0, a0, 32` has *w* = `0t11TT` (= 32), and `WRAPS a0, a0, 8` has *w* = `0tT01` (= −8).

> **Rationale.** Negating the width code turns unsigned into signed, as negating the class digit turns a register form into its immediate form ([§5.2](05-base-instructions.md#52-opcode-map)). Widths above 32 are reserved: values wider than 32 bits are handled as pairs (§6.11), so no instruction needs them yet.

## 6.4 Opcode map

Extension "B" uses class `6` and its negation `U` for computation, as reserved in [§5.2](05-base-instructions.md#52-opcode-map), and class `7` and its negation `S` for memory, mirroring loads (`3`) and stores (`X`).

| Instruction | Opcode | Format | | Instruction | Opcode | Format |
|-------------|--------|:------:|-|-------------|--------|:------:|
| `BAND` | `0h61` (= 163) | R | | `BANDI` | `0hU1` (= −161) | I |
| `BOR` | `0h62` (= 164) | R | | `BORI` | `0hU2` (= −160) | I |
| `BXOR` | `0h63` (= 165) | R | | `BXORI` | `0hU3` (= −159) | I |
| `BSH` | `0h64` (= 166) | R | | `BSHI` | `0hU4` (= −158) | I |
| `WRAPU`, `WRAPS` | `0h65` (= 167) | R | | | | |
| `BMULU`, `BMULS` | `0h66` (= 168) | R | | | | |
| `BMULH` | `0h67` (= 169) | R | | | | |
| `LO8U` | `0h71` (= 190) | I | | `SO8` | `0hS1` (= −188) | S |
| `LO16U` | `0h72` (= 191) | I | | `SO16` | `0hS2` (= −187) | S |
| `LO32U` | `0h74` (= 193) | I | | `SO32` | `0hS4` (= −185) | S |
| `LO8S` | `0h7Z` (= 188) | I | | | | |
| `LO16S` | `0h7Y` (= 187) | I | | | | |
| `LO32S` | `0h7W` (= 185) | I | | | | |

In the memory classes the operation digit is the access size in octets, and **a negative digit marks a signed load**. Stores need no signed form, because a stored value is reduced modulo 256ⁿ either way.

## 6.5 Binary logic

```
BAND   rd, rs1, rs2     x[rd] ← wrap27(bitwise(and, x[rs1], x[rs2]))
BOR    rd, rs1, rs2     x[rd] ← wrap27(bitwise(or,  x[rs1], x[rs2]))
BXOR   rd, rs1, rs2     x[rd] ← wrap27(bitwise(xor, x[rs1], x[rs2]))
```

The immediate forms `BANDI`, `BORI` and `BXORI` use `imm15` in place of x[rs2]. The `fn` field of the register forms MUST be zero.

`wrap27` only matters for operands outside the range of 42-bit signed values; for binary values of up to 32 bits it never changes the result.

| Operation | Result | Why |
|-----------|-------:|-----|
| 12 `BAND` 10 | 8 | binary 1100 and 1010 → 1000 |
| 12 `BOR` 10 | 14 | → 1110 |
| 12 `BXOR` 10 | 6 | → 0110 |
| −8 `BAND` 255 | 248 | −8 is …11111000; masking keeps the low 8 bits |
| 5 `BXOR` −1 | −6 | XOR with all ones is C's `~`: ~*v* = −*v* − 1 |

> **Note.** Signed immediates make natural masks. `BANDI rd, rs, −256` clears the low 8 bits of any value, and `BXORI rd, rs, −1` is bitwise NOT. A mask too wide for `imm15`, such as 2³² − 1, is better written as `WRAPU rd, rs, 32`.

## 6.6 Binary shift

Like the base `SH` ([§5.6](05-base-instructions.md#56-shifts)), the binary shift takes a **signed amount**: positive shifts left, negative shifts right.

```
BSH    rd, rs1, rs2     x[rd] ← bshift(x[rs1], x[rs2])
BSHI   rd, rs1, imm15   x[rd] ← bshift(x[rs1], imm15)

bshift(v, k):
    if k ≥ 64:  return 0
    if k ≥ 0:   return wrap27(v × 2ᵏ)
    else:       return ⌊v / 2⁻ᵏ⌋
```

The `fn` field of `BSH` MUST be zero.

A right shift rounds toward −∞. On an unsigned value, which is never negative, it is C's logical shift. On a signed value it is the arithmetic shift: −7 shifted right by 1 gives −4.

A left shift is exact while the result fits a word. It does **not** wrap to a binary width. For C's `x << k` on an *n*-bit unsigned value, a compiler first discards the bits that would be shifted out:

```
WRAPU  t0, a0, 32 − k       ; keep the low 32 − k bits
BSHI   t0, t0, k            ; result < 2³², exact
```

For a shift amount held in a register, it can build 2ᵏ with `BSH` and multiply with `BMULU` (§6.8).

> **Rationale.** A width-free shift is one instruction instead of a family, and it needs no width field. The amount limit of 64 keeps every intermediate product within 106 bits, so an emulator can compute it in 128-bit host arithmetic ([ADR-0004](../docs/adr/0004-emulator-value-representation.md)). See [ADR-0009](../docs/adr/0009-width-free-binary-operations.md).

## 6.7 Wrapping

```
WRAPU  rd, rs1, n       x[rd] ← wrapU(x[rs1], n)          width code w = n
WRAPS  rd, rs1, n       x[rd] ← wrapS(x[rs1], n)          width code w = −n
```

Both use opcode `0h65` (= 167) with the width code of §6.3 in `fn`. Slot C MUST be zero.

`WRAPU` implements conversion to a C unsigned type and the modulo-2ⁿ wraparound of unsigned arithmetic. `WRAPS` implements conversion to a signed type, two's-complement style.

| Instruction | Input | Result |
|-------------|------:|-------:|
| `WRAPU` *n* = 8 | 300 | 44 |
| `WRAPU` *n* = 8 | −1 | 255 |
| `WRAPS` *n* = 8 | 200 | −56 |
| `WRAPU` *n* = 32 | −1 | 4 294 967 295 |

> **Note.** Wrapping is a ring homomorphism: wrapping after a chain of additions, subtractions and small multiplications gives the same result as wrapping after each one. A compiler can therefore defer `WRAPU`/`WRAPS` until a value is compared, divided, shifted right, stored or passed on, as long as the intermediate values stay within the word. A sum of up to 512 values of 32 bits always does.

## 6.8 Binary multiplication

```
BMULU  rd, rs1, rs2, n  x[rd] ← wrapU(x[rs1] × x[rs2], n)       width code w = n
BMULS  rd, rs1, rs2, n  x[rd] ← wrapS(x[rs1] × x[rs2], n)       width code w = −n
BMULH  rd, rs1, rs2, n  x[rd] ← wrap27(⌊x[rs1] × x[rs2] / 2ⁿ⌋)  w = n, 1 ≤ n ≤ 32
```

The product is exact (up to 54 trits) before it is wrapped or divided. For `BMULH`, a width code outside 1 … 32 raises *illegal-instruction*.

`BMULU`/`BMULS` are needed because base `MUL` followed by `WRAPU` gives the wrong answer whenever the product leaves the word. For 4 294 967 295 × 4 294 967 295:

| Sequence | Result |
|----------|-------:|
| exact product | 18 446 744 065 119 617 025 |
| `MUL` (wraps modulo 3²⁷) | −3 284 523 095 247 |
| `MUL` then `WRAPU` 32 | 1 126 886 193 (wrong) |
| `BMULU` 32 | 1 (correct: (2³² − 1)² ≡ 1 mod 2³²) |
| `BMULH` 32 | 4 294 967 294 (the high 32 bits) |

`BMULH` returns the high part of a product of two 32-bit values, as §6.11 needs for 64-bit multiplication. Because it floors an exact integer product, one instruction serves every combination of signed and unsigned operands.

## 6.9 Octet loads and stores

The effective address is computed as for base loads and stores ([§5.7](05-base-instructions.md#57-loads-and-stores)): `ea ← wrap27(x[rs1] + imm15)`.

```
LO8U   rd, imm15(rs1)   x[rd] ← oct(ea)
LO16U  rd, imm15(rs1)   x[rd] ← oct(ea) + oct(ea+1) × 2⁸
LO32U  rd, imm15(rs1)   x[rd] ← oct(ea) + oct(ea+1) × 2⁸ + oct(ea+2) × 2¹⁶ + oct(ea+3) × 2²⁴
LO8S   rd, imm15(rs1)   x[rd] ← wrapS(the LO8U value, 8)
LO16S  rd, imm15(rs1)   x[rd] ← wrapS(the LO16U value, 16)
LO32S  rd, imm15(rs1)   x[rd] ← wrapS(the LO32U value, 32)

SO8    rs2, imm15(rs1)  M[ea]       ← wrapU(x[rs2], 8)
SO16   rs2, imm15(rs1)  M[ea + i]   ← ⌊wrapU(x[rs2], 16) / 2⁸ⁱ⌋ mod 2⁸,  for i = 0, 1
SO32   rs2, imm15(rs1)  M[ea + i]   ← ⌊wrapU(x[rs2], 32) / 2⁸ⁱ⌋ mod 2⁸,  for i = 0 … 3
```

All addresses `ea + i` are wrapped with `wrap27`. Octet accesses have no alignment requirement.

- A load raises *invalid-octet* if **any** tryte it reads is outside 0 … 255. It then has no effect.
- A store never fails on the value: it always writes the value modulo 256ⁿ, as a C conversion to an unsigned type does.

**Example.** The trytes 44, 41, 12, 228 at ascending addresses hold the 32-bit value 44 + 41 × 2⁸ + 12 × 2¹⁶ + 228 × 2²⁴ = 3 826 002 220. `LO32U` loads 3 826 002 220; `LO32S` loads 3 826 002 220 − 2³² = −468 965 076.

> **Note.** `LO8U` differs from the base `LT` only in its range check. A tryte written by ternary code can hold any value in ±9 841; reading it as an octet is a bug that `LO8U` reports where it happens.

## 6.10 Exceptions

Extension "B" adds one exception to those of [§5.10](05-base-instructions.md#510-exceptions):

| Exception | Raised by |
|-----------|-----------|
| *invalid-octet* | an octet load (`LO8U` … `LO32S`) that reads a tryte outside 0 … 255 |

*illegal-instruction* is also raised for a reserved width code (§6.3) and for a non-zero `fn` in `BAND`, `BOR`, `BXOR` or `BSH`.

Octet loads and stores raise *load-access-fault* and *store-access-fault* as base loads and stores do ([§5.7](05-base-instructions.md#57-loads-and-stores)). An octet load checks for access faults before it checks octet values.

## 6.11 Values wider than 32 bits (informative)

A 64-bit binary value *v* is held as two 32-bit halves, as on a 32-bit binary machine ([ADR-0010](../docs/adr/0010-64-bit-values-as-32-bit-pairs.md)):

> *v* = hi × 2³² + lo, with lo in 0 … 2³² − 1, and hi unsigned or signed according to the type of *v*.

In memory it is 8 octets, lo first. It is loaded with `LO32U` for lo and `LO32U` or `LO32S` for hi.

**Addition.** With *a* in (`a1`, `a0`) and *b* in (`a3`, `a2`), as (hi, lo):

```
ADD    a0, a0, a2       ; exact sum of the low halves, below 2³³
BSHI   t0, a0, −32      ; carry ← ⌊sum / 2³²⌋: 0 or 1
WRAPU  a0, a0, 32       ; low half of the result
ADD    a1, a1, a3
ADD    a1, a1, t0
WRAPU  a1, a1, 32       ; WRAPS for a signed result
```

For example, (1, 4 294 967 295) + (0, 1): the low sum is 4 294 967 296, the carry is 1, and the result is (2, 0), i.e. 2 × 2³² = 8 589 934 592.

**Comparison.** One `B3` on the high halves, then one on the low halves, orders two 64-bit values correctly whether they are signed or unsigned. The high halves carry the sign and the low halves are always non-negative.

**Multiplication.** The low 64 bits of *a* × *b* are lo = `BMULU`(a.lo, b.lo, 32) and hi = `BMULH`(a.lo, b.lo, 32) + `BMULU`(a.lo, b.hi, 32) + `BMULU`(a.hi, b.lo, 32), wrapped to 32 bits.

**Division** of 64-bit values is done by a library routine.

## 6.12 Pseudo-instructions (informative)

| Pseudo-instruction | Expansion | Meaning |
|--------------------|-----------|---------|
| `BNOT rd, rs` | `BXORI rd, rs, −1` | bitwise NOT (C's `~`) |
| `BSHL rd, rs, k` | `BSHI rd, rs, k` | binary shift left by constant *k* |
| `BSHR rd, rs, k` | `BSHI rd, rs, −k` | binary shift right by constant *k*, rounding toward −∞ |
| `ZEXT8 rd, rs` | `WRAPU rd, rs, 8` | to `unsigned char` |
| `SEXT8 rd, rs` | `WRAPS rd, rs, 8` | to `signed char` |
| `ZEXT16 rd, rs` | `WRAPU rd, rs, 16` | to `unsigned short` |
| `SEXT16 rd, rs` | `WRAPS rd, rs, 16` | to `short` |
| `ZEXT32 rd, rs` | `WRAPU rd, rs, 32` | to `unsigned int` |
| `SEXT32 rd, rs` | `WRAPS rd, rs, 32` | to `int` |

## 6.13 Worked example (informative)

The 32-bit FNV-1a hash of an octet string. On entry `a0` points to the string and `a1` holds its length; on return `a0` holds the hash. The offset basis is 2 166 136 261 = 110 051 × 3⁹ + 2 428, and the FNV prime is 16 777 619 = 852 × 3⁹ + 7 703 ([§4.5](04-instruction-encoding.md#45-building-constants)).

| # | Assembly | Word |
|--:|----------|------|
| 0 | `fnv1a: LUI   t0, 110051` | `0h6NZZB51` (= 2166141988) |
| 1 | `       ADDI  t0, t0, 2428` | `0h39YBBZ1` (= 1290563254) |
| 2 | `       LUI   t2, 852` | `0h15MD51` (= 16779529) |
| 3 | `       ADDI  t2, t2, 7703` | `0hBM8DDZ1` (= 4093955353) |
| 4 | `loop:  B3    a1, zero, done, done, +1` | `0h32970643` (= 32288765322) |
| 5 | `       LO8U  t1, 0(a0)` | `0h5C71` (= 107353) |
| 6 | `       BXOR  t0, t0, t1` | `0hCBB63` (= 6601989) |
| 7 | `       BMULU t0, t0, t2, 32` | `0h15DBB66` (= 466298457) |
| 8 | `       ADDI  a0, a0, 1` | `0h155Z1` (= 633475) |
| 9 | `       ADDI  a1, a1, −1` | `0hZ66Z1` (= −408995) |
| 10 | `       JAL   zero, loop` | `0hU041` (= −117989) |
| 11 | `done:  ADDI  a0, t0, 0` | `0hB5Z1` (= 220132) |
| 12 | `       JALR  zero, ra, 0` | `0h1042` (= 19793) |

The loop body (#5 to #7) is the whole algorithm: load an octet, `XOR` it in, multiply modulo 2³². For the one-octet string "a" (octet 97), the result is 3 826 002 220, hexadecimal E40C292C, the published FNV-1a value.

**Decoding #7 by hand.** `0h15DBB66` splits, from the right, into digits `6` and `6` (opcode `0h66` = `BMUL`), `B` (slot A = `p11` = `t0`), `B` (slot B = `t0`), `D` (slot C = `p13` = `t2`), and `15` (`fn` = 1 × 27 + 5 = 32, so `BMULU` with *n* = 32).

## 6.14 Open questions

- The size and object representation of C pointers. An address needs 43 bits as a signed binary value; the C ABI must choose 6 or 8 octets and a conversion sequence.
- Whether a fused add-and-wrap instruction is worth its opcode, given deferred wrapping (§6.7).
- Bit-manipulation instructions common in binary ISAs: count leading or trailing zeros, population count, byte swap.
- Whether widths above 32 should be defined, for example for 41-bit unsigned arithmetic within one word.
