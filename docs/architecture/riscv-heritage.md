# TRIUNE and RISC-V: What We Inherited and Why

**Status:** Draft

TRIUNE was not designed from a blank page. Much of TISA and its toolchain follows RISC-V, the most recent member of the RISC line, and the Unix tradition around it. This document lists what was inherited, what is genuinely ternary, and where an inherited choice deserves a second look.

It complements the [design lineage](overview.md#design-lineage) section of the overview, which compares the two instruction sets trait by trait. TISA is not compatible with RISC-V. Every inherited choice was adopted by a decision of its own, recorded in an ADR or in the specification.

## What TRIUNE inherits

The left column is the RISC-V or RISC/Unix convention. The right column says where TRIUNE adopts it.

| Inherited | In TRIUNE | Where |
|-----------|-----------|-------|
| Fixed-length instructions in a few formats, with register fields in fixed positions (RISC-V's R, I, S, U, J and B formats) | One 27-trit word per instruction, in formats R, I, S, U, J and B3 | [§4.1](../../spec/04-instruction-encoding.md#41-principles), [§4.3](../../spec/04-instruction-encoding.md#43-formats) |
| A register hardwired to zero (`x0`) | `r0`, also named `zero` | [§2.1](../../spec/02-programmer-model.md#21-general-purpose-registers), [§5.1](../../spec/05-base-instructions.md#the-zero-register) |
| An all-zero instruction word that is illegal, so that running into zeroed memory traps | The same rule | [§4.6](../../spec/04-instruction-encoding.md#46-reserved-encodings) |
| No condition flags | Comparisons write a register | [§2.4](../../spec/02-programmer-model.md#24-no-condition-flags) |
| `LUI` and `AUIPC`, followed by `ADDI` or a load, to build any constant or `pc`-relative address in two instructions | The same pair, with an 18-trit upper immediate | [§4.5](../../spec/04-instruction-encoding.md#45-building-constants), [§5.8](../../spec/05-base-instructions.md#upper-immediates) |
| The assembler operators `%hi` and `%lo`, and the `LI` and `LA` pseudo-instructions | The same names and roles | [§10.4](../../spec/10-assembly-language.md#104-operands), [§10.6](../../spec/10-assembly-language.md#106-pseudo-instructions) |
| `JAL` for direct jumps and calls with a link register, `JALR` for indirect ones | The same two instructions, with offsets counted in instructions | [§5.8](../../spec/05-base-instructions.md#58-control-transfer) |
| ABI register names (`ra`, `sp`, `gp`, `tp`, `a0`…, `t0`…, `s0`…) and roles, with `s0` as frame pointer | The same names and roles over 27 registers | [§11.4](../../spec/11-c-abi.md#114-registers), [ADR-0016](../adr/0016-c-calling-convention.md) |
| Arguments in registers from left to right, 64-bit values in register pairs, a hidden pointer for large returned structures | The same rules | [§11.5](../../spec/11-c-abi.md#115-calling-a-function), [ADR-0016](../adr/0016-c-calling-convention.md) |
| A small base set with optional, named extensions | The base set plus the optional extension "B" | [§6.1](../../spec/06-binary-extension.md#61-conformance), [ADR-0003](../adr/0003-posix-and-binary-interop.md) |
| `ECALL` and `EBREAK` to call the environment and a debugger | The same two instructions; the service number is in a register | [§5.9](../../spec/05-base-instructions.md#59-system-instructions), [§9.4](../../spec/09-platform.md#94-environment-calls), [ADR-0013](../adr/0013-minimal-tvm-environment.md) |
| 64-bit integers as pairs of 32-bit halves, as on 32-bit RISC-V (RV32) | `long` and `long long` as pairs | [§6.11](../../spec/06-binary-extension.md#611-values-wider-than-32-bits-informative), [ADR-0010](../adr/0010-64-bit-values-as-32-bit-pairs.md) |
| The LP64 data model of 64-bit Unix systems | `int` 32 bits; `long` and pointers 64 bits; `size_t` 32 bits since ADR-0050 | [§11.1](../../spec/11-c-abi.md#111-data-types), [ADR-0015](../adr/0015-c-data-model.md), [ADR-0050](../adr/0050-32-bit-sizes.md) |
| The syntax of the GNU assembler: one statement per line, `label:`, dotted directives, `.global`, `.macro`, `.include` | The same style, with `;` for comments | [chapter 10](../../spec/10-assembly-language.md), [ADR-0014](../adr/0014-assembly-language.md), [ADR-0020](../adr/0020-assembly-sections-and-expressions.md) |
| Relocatable objects with `.text`, `.rodata`, `.data` and `.bss`, global and external symbols, relocations, and a linker that joins them | Text objects and a fixed-layout linker | [chapter 12](../../spec/12-objects-and-linking.md), [ADR-0017](../adr/0017-object-format.md), [ADR-0021](../adr/0021-text-objects-and-fixed-layout.md) |
| A C ABI and a POSIX target, so that existing C programs can run | Tri-C under the BiT model | [ADR-0003](../adr/0003-posix-and-binary-interop.md), [chapter 11](../../spec/11-c-abi.md) |

**Why inherit at all.** Each of these is a solved problem, and RISC-V solves it in a form that is documented and widely taught. A student who already knows RISC-V can read TISA by noticing differences, not by learning a new vocabulary. And every inherited convention is one less design question standing between the project and its real subject, which is balanced ternary.

## What is genuinely ternary

These parts have no RISC-V counterpart, or replace one with something that only makes sense with three-valued digits.

| Feature | What it does | Where |
|---------|--------------|-------|
| The three-way branch `B3` | Compares two registers and goes to one of three targets: less, equal or greater. Every two-way branch is a special case, and a three-way decision needs one branch instead of two. | [§4.4](../../spec/04-instruction-encoding.md#44-the-three-way-branch) |
| One shift with a signed amount | `SH` shifts left for a positive amount and right for a negative one. A right shift rounds to nearest, and there is no logical/arithmetic distinction, because there is no sign trit. | [§5.6](../../spec/05-base-instructions.md#56-shifts), [ADR-0007](../adr/0007-signed-shift-amount.md) |
| Division in three rounding modes | One trit of `DIV` and `REM` selects truncation, rounding to nearest or floor. Nearest is what discarding low trits does naturally. | [§5.3](../../spec/05-base-instructions.md#53-integer-arithmetic), [ADR-0006](../adr/0006-division-rounding-modes.md) |
| Kleene logic | Tritwise minimum and maximum are Kleene AND and OR, and negation is Kleene NOT. Tri-C writes them with C's `&`, `\|` and `~`. | [§5.5](../../spec/05-base-instructions.md#55-tritwise-logic), [§11.7](../../spec/11-c-abi.md#117-tri-c-extensions), [ADR-0019](../adr/0019-tri-c-ternary-operators.md) |
| A symmetric opcode map | Negating the class digit of an opcode turns a register form into its immediate form, and a load into its store. | [§5.2](../../spec/05-base-instructions.md#52-opcode-map), [ADR-0005](../adr/0005-opcode-map-and-strict-decoding.md) |
| The Binary-in-Ternary model | C's binary types live in ternary memory as one octet per tryte and in registers as their integer values. Extension "B" supplies the binary operations. | [ADR-0003](../adr/0003-posix-and-binary-interop.md), [ADR-0008](../adr/0008-octet-per-tryte-binary-storage.md), [chapter 6](../../spec/06-binary-extension.md) |
| Alignment to 24 | The stack, `malloc` and the linker's sections use 24, the least common multiple of 8, the largest binary alignment, and 3, the alignment of a word. A structure is aligned to the least common multiple of its members' alignments. | [§11.3](../../spec/11-c-abi.md#113-structures-and-unions), [§11.6](../../spec/11-c-abi.md#116-the-stack), [ADR-0015](../adr/0015-c-data-model.md) |

Some smaller differences also come from the number system: immediates need no sign extension, and `%hi`/`%lo` need no correction term ([§4.1](../../spec/04-instruction-encoding.md#41-principles)). The [overview](overview.md#where-tisa-departs-from-risc-v) lists them.

## Debatable inheritances

Some inherited choices were adopted because they are familiar, not because ternary hardware needs them. They work, but they deserve to be named.

**Natural alignment without a gain.** Octet loads and stores have no alignment requirement ([§6.9](../../spec/06-binary-extension.md#69-octet-loads-and-stores)), so aligning an `int` to 4 or a `long` to 8 makes no access faster on TRIUNE. ADR-0015 says so plainly: natural alignment is kept only so that structures have the same layout as on other LP64 platforms, at the cost of padding. Worse, mixing binary alignments with the ternary word forced the value 24, and since the initial `sp`, 19 683 + *S*, is odd, start-up code must round it down before calling C ([§11.6](../../spec/11-c-abi.md#116-the-stack)). The benefit is real but indirect: file formats and ported code that assume these layouts keep working.

**An ABI imported ready-made.** The register roles of [ADR-0016](../adr/0016-c-calling-convention.md) are the draft of §2.3 adopted unchanged, and that draft follows RISC-V's names and proportions. No measurement chose six argument registers, six temporaries and ten saved registers out of 27. The draft does use one ternary feature, by giving most saved registers negative numbers and most caller-saved ones positive numbers, but it does not use the symmetry for anything. A convention measured against code that `tricc` generates might divide the registers differently. Changing it later would mean a new ADR and would break the assembly written so far.

**The 18 + 9 split of `%hi` and `%lo`.** `LUI` holds 18 trits and is scaled by 3⁹, so `%lo` covers only 9 trits, although the I format has room for 15. The shape is RISC-V's: an upper part and a lower part filling two instructions. The sizes come from the formats, not from ternary: 18 + 9 = 27 covers a word exactly, and a 9-trit `%lo` is one tryte, so it is always within ±9 841. The balanced split needs no correction term, which is a genuine gain over RISC-V. But six trits of every immediate that holds a `%lo` stay unused. A different split would require a different U format, which is a decision for an ADR, not for this document.

These are not errors. They are the price of a familiar shape, and this document records that it was paid knowingly.
