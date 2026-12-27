# 10. Assembly Language

**Status:** Draft

This chapter defines the TRIUNE assembly language: the text that an assembler such as TAS translates into an object ([chapter 12](12-objects-and-linking.md)) or a program image. It does not change the architecture; it fixes how the instructions of chapters 5 and 6 are written, so that every tool reads and writes the same language. The decisions are recorded in [ADR-0014](../docs/adr/0014-assembly-language.md) and [ADR-0020](../docs/adr/0020-assembly-sections-and-expressions.md).

## 10.1 Lines and comments

A source file is text, read line by line. A `;` starts a comment that runs to the end of the line, except inside a string. Blank lines are ignored. Source files use the extension `.s`.

Each line holds at most one **statement**, optionally preceded by one or more labels:

```
[label:]… [instruction | directive] [; comment]
```

## 10.2 Tokens

| Token | Form | Case |
|-------|------|------|
| Mnemonic | a name from chapters 5 and 6 or §10.6, such as `ADDI`, `DIV.N`, `WRAPU` | insensitive |
| Register | `r0`, `p1` … `p13`, `n1` … `n13`, or an ABI name such as `a0` ([§2.3](02-programmer-model.md#23-abi-conventions-informative)) | insensitive |
| Directive | `.` followed by a name, such as `.word` | insensitive |
| Label | a letter or `_`, followed by letters, digits and `_` | **sensitive** |
| Number | decimal digits, or a `0t` or `0h` literal ([§1.4](01-data-types.md#14-textual-notation)) | as in §1.4 |
| Real number | decimal digits with a point, an exponent of 10 after `e`, or both; or a `0t` literal with a point, an exponent of 3 after `p`, or both | as in §1.4 |
| Character | one character or escape between `'` and `'` | n/a |
| String | text between `"` and `"` | n/a |
| Operator | `+`, `-`, `*`, `/`, `%`, `(`, `)` | n/a |

A label MUST NOT be spelled like a register name in any case, so that `a0` is always a register. Constants (§10.7) and macro names (§10.8) follow the rules of labels.

Strings are sequences of octets: each character is written as its UTF-8 octets, and the escapes `\n`, `\t`, `\r`, `\0`, `\\`, `\"` and `\xHH` (two hexadecimal digits) give one octet each. A character literal is a number: the value of its one octet. Its character MUST be a single octet in UTF-8, or one escape; `\'` is also an escape there. For example, `'A'` is 65 and `'\n'` is 10.

## 10.3 Sections, labels and the location counter

Output goes to **sections** of four kinds: `.text` for code, `.rodata` for constant data, `.data` for other data and `.bss` for data that starts as zeros. A file starts in `.text`; the directives of the same names switch to another section. `.section` switches to a section named by its kind and a suffix, such as `.text.main` ([§12.1](12-objects-and-linking.md#121-contents-of-an-object)); a compiler can put each function in its own section, so that a linker can leave out the ones a program does not use ([§12.4](12-objects-and-linking.md#124-linking)).

Each section has its own **location counter**, the offset of the next tryte the assembler emits into it. Every location counter starts at 0. Section addresses are fixed only by linking ([§12.4](12-objects-and-linking.md#124-linking)); a program assembled to an image is linked alone, so its `.text` starts at `0h1000` (= 19683), the first address of RAM in the minimal environment ([§9.2](09-platform.md#92-memory-map)).

A label definition `name:` gives `name` the current section and the value of its location counter. Each label MUST be defined exactly once. A label may be used before it is defined. Labels are local to their file unless `.global` (§10.7) exports them.

An instruction MUST start at an offset that is a multiple of 3; the assembler does not insert padding on its own. `.align` (§10.7) pads explicitly. A section of kind `.bss` holds no instructions or data, only space.

A section's **alignment** is the least common multiple of 3, if it holds an instruction, and of every `.align` *n* in it. The linker places the section at a multiple of its alignment, so offsets that are multiples of *n* become addresses that are multiples of *n*.

## 10.4 Operands

### Values

Where an instruction or directive takes a value, it accepts an **expression**:

| Form | Value |
|------|-------|
| a number or a character literal | the number |
| a label | the label's address |
| a constant | its value (§10.7) |
| `+e`, `-e` | *e*, −*e* |
| `a * b`, `a / b`, `a % b` | product, quotient truncated toward zero, remainder with the sign of *a* |
| `a + b`, `a - b` | sum, difference |
| `(e)` | *e* |
| `%hi(e)` | *h*, where *e* = *h* × 3⁹ + *l* and *l* is the balanced value of the low 9 trits of *e* |
| `%lo(e)` | *l*, with \|*l*\| ≤ 9 841 |

Unary operators bind tightest, then `*`, `/` and `%`, then `+` and `-`; operators of equal precedence group from the left. For any word *x*, `LUI rd, %hi(x)` followed by `ADDI rd, rd, %lo(x)` loads *x* ([§4.5](04-instruction-encoding.md#45-building-constants)).

Every expression is either **absolute**, a number, or **relocatable**, a label plus a number:

- A label is relocatable. A number, a character literal or a constant is absolute.
- A relocatable value plus or minus an absolute one is relocatable. The difference of two labels in the same section is absolute.
- Every other combination of a relocatable value is an error: for example, the sum of two labels, or a label times 2.
- `%hi` and `%lo` take the kind of their operand.

The assembler computes absolute values itself. A relocatable value is computed by the linker, through a relocation ([§12.3](12-objects-and-linking.md#123-relocations)), unless the assembler can compute it, as for a branch within one section.

A value MUST fit the field it is placed in, or the assembler, or the linker, reports an error. There is no silent truncation.

**Example.** For *x* = 2 166 136 261, `%hi(x)` is 110 051 and `%lo(x)` is 2 428, as in [§6.13](06-binary-extension.md#613-worked-example-informative).

### Memory operands

Loads and stores write their address as `imm(rs1)`. The `imm` part is a value and may be omitted, which means 0: `LW t0, (sp)` is `LW t0, 0(sp)`.

### Targets

The targets of `JAL` and `B3`, and of the branch and jump pseudo-instructions, are **offsets counted in instructions** ([§5.8](05-base-instructions.md#58-control-transfer)):

- An **absolute** expression is the offset itself: `+1` is the next instruction, `0` is the branch itself, `-3` is three instructions back.
- A **relocatable** expression, such as a label, is an address, converted to (address − address of the instruction) / 3. The address MUST be a multiple of 3.

If the offset does not fit the field (±121 for `B3`, ±193 710 244 for `JAL`), the assembler MUST report an error; it MUST NOT replace the instruction by a longer sequence.

> **Rationale.** Reading a number as an offset is what the hardware encodes and what a disassembler prints, so disassembled code reassembles to the same words.

## 10.5 Instructions

Every instruction of chapters 5 to 8 and 13 is written as its mnemonic followed by its operands:

| Kind | Syntax | Examples |
|------|--------|----------|
| R-format | `OP rd, rs1, rs2` | `ADD t0, t0, a0` |
| Division | `DIV`, `DIV.N`, `DIV.F`, `REM`, `REM.N`, `REM.F` + `rd, rs1, rs2` | `DIV.F a0, a0, a1` |
| Wrapping | `WRAPU` or `WRAPS rd, rs1, n` | `WRAPU a0, a0, 32` |
| Binary multiply | `BMULU` or `BMULS rd, rs1, rs2, n`; `BMULH rd, rs1, rs2, n` | `BMULU t0, t0, t2, 32` |
| I-format | `OP rd, rs1, value` | `ADDI a0, a0, -1` |
| Loads | `OP rd, imm(rs1)` | `LO8U t1, 0(a0)` |
| Stores | `OP rs2, imm(rs1)` | `SW ra, -3(sp)` |
| `JALR` | `JALR rd, rs1, value` | `JALR zero, ra, 0` |
| `JAL` | `JAL rd, target` | `JAL ra, fib` |
| `B3` | `B3 rs1, rs2, target, target, target` | `B3 a0, zero, done, done, +1` |
| Upper immediates | `LUI` or `AUIPC rd, value` | `LUI t0, %hi(table)` |
| System | `ECALL`, `EBREAK`, `SRET`, `MRET`, `WFI` | |
| CSR access | `CSRRW`, `CSRRS` or `CSRRC rd, csr, rs1` | `CSRRW sp, mscratch, sp` |
| Atomic access | `LR.W rd, (rs1)`; `SC.W rd, rs2, (rs1)` | `SC.W t1, t0, (a0)` |
| Fence | `SFENCE.VMA rs1` | `SFENCE.VMA zero` |
| Real numbers | as in [§13.5](13-ternary-reals.md#135-computation) and [§13.6](13-ternary-reals.md#136-loads-and-stores) | `FADD.D f1, f1, g2`, `FLD f2, 0(a0)` |

*n* is a width of 1 … 32 bits ([§6.3](06-binary-extension.md#63-conventions)).

A *csr* operand is the name of a CSR from [§7.2](07-privileged.md#72-control-and-status-registers), in lower case (`mstatus`), or an absolute value: the CSR number. A CSR name is not a label and cannot be used in other expressions.

A register of real numbers is `f0` … `f13` or `g1` … `g13`, in any case. These are names of registers only where an instruction takes one: elsewhere a label MAY be called `f1`.

## 10.6 Pseudo-instructions

An assembler MUST accept the pseudo-instructions of [§5.11](05-base-instructions.md#511-pseudo-instructions-informative), [§6.12](06-binary-extension.md#612-pseudo-instructions-informative), [§7.8](07-privileged.md#pseudo-instructions-informative) and [§13.8](13-ternary-reals.md#138-pseudo-instructions-informative), with their expansions, and the following two:

| Pseudo-instruction | Expansion | Words |
|--------------------|-----------|------:|
| `LI rd, v` | `ADDI rd, zero, v` if \|*v*\| ≤ 7 174 453; otherwise `LUI rd, %hi(v)` and `ADDI rd, rd, %lo(v)` | 1 or 2 |
| `LA rd, x` | `AUIPC rd, %hi(d)` and `ADDI rd, rd, %lo(d)`, where *d* = wrap27(*x* − the address of the `AUIPC`); if *x* is absolute and known on its line, `LUI rd, %hi(x)` and `ADDI rd, rd, %lo(x)` | 2 |

`LI` accepts only an absolute value known on its line (§10.7), never a label, so its size is known before any label is resolved. `LA` accepts any value. It loads a relocatable value relative to `pc`, so the code does not depend on where it is loaded. An absolute value does not depend on `pc`, so `LA` loads it as `LI` would, in two words.

In `CALL L` and `J L`, *L* is a target (§10.4). In the branch pseudo-instructions (`BEQ` … `BGE`), the target replaces *L* in the expansion and `+1` is the fall-through offset.

## 10.7 Directives

| Directive | Effect |
|-----------|--------|
| `.text`, `.rodata`, `.data`, `.bss` | Continue in that section (§10.3). |
| `.section` *name* | Continue in section *name*: a kind, optionally followed by `.` and a suffix spelled like a label, such as `.text.main` (§10.3). `.section .text` is `.text`. |
| `.global` *name*, … | Make each label or constant visible to other objects. `.globl` is a synonym. |
| `.equ` *name*, *v* | Define the constant *name* with the absolute value *v*. |
| `.org` *n* | Set the location counter of the current section to *n*, emitting zero trytes. *n* MUST NOT be below the location counter. |
| `.align` [*n*] | Emit zero trytes until the location counter is a multiple of *n*, which MUST divide 24. Without *n*, align to 3. |
| `.space` *n* | Emit *n* zero trytes; *n* is non-negative. |
| `.tryte` *v*, … | Emit each value as one tryte, in ±9 841. |
| `.word` *v*, … | Emit each value as one word, 3 trytes, least significant first ([§3.2](03-memory-model.md#32-multi-tryte-values)). |
| `.tfloat` *r*, … | Emit each number as an `F27`, one word ([§13.1](13-ternary-reals.md#131-formats)). |
| `.tdouble` *r*, … | Emit each number as an `F54`, two words, the low one first. |
| `.octet` *v*, … | Emit each value as 1 octet ([§6.2](06-binary-extension.md#in-memory)). |
| `.o16` *v*, … | Emit each value as 2 octets, least significant first. |
| `.o32` *v*, … | Emit each value as 4 octets, least significant first. |
| `.o64` *v*, … | Emit each value as 8 octets, least significant first. |
| `.ascii` "*s*", … | Emit the octets of each string. |
| `.asciz` "*s*", … | As `.ascii`, followed by a 0 octet after each string. |
| `.entry` *v* | Make *v* the entry point. At most one `.entry` is allowed. |
| `.loc` *n*, "*s*" | The instructions that follow come from line *n* of the source file *s*. Without *s*, the file stays the same; the first `.loc` MUST have one. With *n* = 0, their source is not known. It emits nothing, and is for a debugger ([§12.8](12-objects-and-linking.md#128-maps)). |
| `.macro`, `.endm`, `.include` | See §10.8. |

The operands of `.org`, `.align`, `.space`, `.equ` and `.loc`, the number of `LI` and the widths of chapter 6 MUST be absolute expressions whose constants are defined on earlier lines, so that the assembler knows them when it reads the line. Constants MUST NOT be defined twice or share a name with a label.

An operand *r* is a number or a real number, `inf` or `nan`, with an optional sign. It is cut to the format ([§13.2](13-ternary-reals.md#132-results)) from its exact value.

An octet directive of *n* bits accepts values in −2ⁿ⁻¹ … 2ⁿ − 1 and emits the value modulo 2ⁿ, as an octet store does ([§6.9](06-binary-extension.md#69-octet-loads-and-stores)). Directives that emit data have no alignment requirement. Of the data directives, only `.word`, `.o32` and `.o64` accept a relocatable value; the others need absolute ones.

## 10.8 Macros and inclusion

```
.macro name [param, …]
        body
.endm
```

defines a macro. The lines between `.macro` and `.endm` are its body; they are not assembled where they are written. A macro MUST be defined before it is used, and MUST NOT be named like a mnemonic, a pseudo-instruction or another macro. Macro names, like mnemonics, are case-insensitive.

A statement `name arg, …` **expands** the macro. Its arguments are the texts between the commas, with surrounding spaces removed; commas inside parentheses or strings do not separate arguments. Each argument is required. The body is assembled in place of the statement, with:

- `\param` replaced by the text of the corresponding argument;
- `\@` replaced by a number that differs in every expansion, so that the body can define labels such as `loop\@`.

A body MAY expand other macros, but a macro MUST NOT expand itself, directly or through others. `.macro` MUST NOT appear in a body.

`.include "file"` assembles the lines of *file* in place of the directive. A relative path is relative to the directory of the file that contains the directive. A file MUST NOT include itself, directly or through others.

> **Note.** Expansion and inclusion are textual. An error inside a macro body is reported at the statement that expanded it.

## 10.9 Assembling a program

An assembler produces either an **object** ([chapter 12](12-objects-and-linking.md)) or a **program image** ([§9.5](09-platform.md#95-program-images)). An image is the object linked alone ([§12.4](12-objects-and-linking.md#124-linking)).

In an object:

- every label and constant named by `.global` is a global symbol;
- a label used but not defined in the file is an external symbol;
- the **entry point** is the value of `.entry` if there is one; otherwise the address of the label `_start`, if the file defines it; otherwise the object has none.

An assembler MUST reject a program, with the file and line of the error, if it contains:

- an unknown mnemonic, directive or macro, or the wrong number or kind of operands;
- a label or constant defined twice, a label spelled like a register, or a `.global` name not defined in the file;
- an expression that combines relocatable values in a way §10.4 does not allow, or an absolute expression that is not known where §10.7 requires it;
- a value that does not fit its field, or a target out of range or not a multiple of 3;
- an instruction at an offset that is not a multiple of 3, or an instruction or data in `.bss`;
- an entry point that is not a multiple of 3;
- a macro or inclusion error of §10.8.

When the output is an image, a label used but never defined is also an error.

## 10.10 Example (informative)

This program prints "Hello, world!" and exits. It assembles to exactly the image of [§9.5](09-platform.md#95-program-images): `LA` becomes `AUIPC a1, 0` and `ADDI a1, a1, 21`, because `message` lies 21 trytes after the `AUIPC`.

```
; Prints "Hello, world!" and exits with status 0.
_start:
        LI      a5, 2           ; service: write
        LI      a0, 1           ; descriptor: standard output
        LA      a1, message
        LI      a2, 14          ; count: 14 octets
        ECALL
        LI      a5, 1           ; service: exit
        LI      a0, 0           ; status 0
        ECALL
message:
        .ascii  "Hello, world!\n"
```

The routine of [§5.12](05-base-instructions.md#512-worked-example-informative), written with labels:

```
sum:    LI      t0, 0
loop:   B3      a0, zero, done, done, +1
        ADD     t0, t0, a0
        ADDI    a0, a0, -1
        J       loop
done:   MV      a0, t0
        RET
```

## 10.11 Open questions

- Conditional assembly (`.if`, `.ifdef`).
