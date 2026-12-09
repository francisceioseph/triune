# 10. Assembly Language

**Status:** Draft

This chapter defines the TRIUNE assembly language: the text that an assembler such as TAS translates into a program image. It does not change the architecture; it fixes how the instructions of chapters 5 and 6 are written, so that every tool reads and writes the same language. The decisions are recorded in [ADR-0014](../docs/adr/0014-assembly-language.md).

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
| Number | decimal with optional `-` or `+`, or a `0t` or `0h` literal ([§1.4](01-data-types.md#14-textual-notation)) | as in §1.4 |
| String | text between `"` and `"` | n/a |

A label MUST NOT be spelled like a register name in any case, so that `a0` is always a register.

Strings are sequences of octets: each character is written as its UTF-8 octets, and the escapes `\n`, `\t`, `\r`, `\0`, `\\`, `\"` and `\xHH` (two hexadecimal digits) give one octet each.

## 10.3 Labels and the location counter

The assembler keeps a **location counter**, the address of the next tryte it emits. It starts at `0h1000` (= 19683), the first address of RAM in the minimal environment ([§9.2](09-platform.md#92-memory-map)).

A label definition `name:` gives `name` the value of the location counter. Each label MUST be defined exactly once. A label may be used before it is defined.

An instruction MUST start at an address that is a multiple of 3; the assembler does not insert padding on its own. `.align` (§10.7) pads explicitly.

## 10.4 Operands

### Values

Where an instruction or directive takes a value, it accepts:

| Form | Value |
|------|-------|
| a number | the number |
| a label | the label's address |
| `%hi(x)` | *h*, where *x* = *h* × 3⁹ + *l* and *l* is the balanced value of the low 9 trits of *x* |
| `%lo(x)` | *l*, with \|*l*\| ≤ 9 841 |

In `%hi` and `%lo`, *x* is a number or a label. For any word *x*, `LUI rd, %hi(x)` followed by `ADDI rd, rd, %lo(x)` loads *x* ([§4.5](04-instruction-encoding.md#45-building-constants)).

A value MUST fit the field it is placed in, or the assembler reports an error. There is no silent truncation.

**Example.** For *x* = 2 166 136 261, `%hi(x)` is 110 051 and `%lo(x)` is 2 428, as in [§6.13](06-binary-extension.md#613-worked-example-informative).

### Memory operands

Loads and stores write their address as `imm(rs1)`. The `imm` part is a value and may be omitted, which means 0: `LW t0, (sp)` is `LW t0, 0(sp)`.

### Targets

The targets of `JAL` and `B3`, and of the branch and jump pseudo-instructions, are **offsets counted in instructions** ([§5.8](05-base-instructions.md#58-control-transfer)):

- A **number** is the offset itself: `+1` is the next instruction, `0` is the branch itself, `−3` is three instructions back.
- A **label** is converted to (label − address of the instruction) / 3. The label MUST be a multiple of 3.

If the offset does not fit the field (±121 for `B3`, ±193 710 244 for `JAL`), the assembler MUST report an error; it MUST NOT replace the instruction by a longer sequence.

> **Rationale.** Reading a number as an offset is what the hardware encodes and what a disassembler prints, so disassembled code reassembles to the same words.

## 10.5 Instructions

Every instruction of chapters 5 and 6 is written as its mnemonic followed by its operands:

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
| System | `ECALL`, `EBREAK` | |

*n* is a width of 1 … 32 bits ([§6.3](06-binary-extension.md#63-conventions)).

## 10.6 Pseudo-instructions

An assembler MUST accept the pseudo-instructions of [§5.11](05-base-instructions.md#511-pseudo-instructions-informative) and [§6.12](06-binary-extension.md#612-pseudo-instructions-informative), with their expansions, and the following two:

| Pseudo-instruction | Expansion | Words |
|--------------------|-----------|------:|
| `LI rd, v` | `ADDI rd, zero, v` if \|*v*\| ≤ 7 174 453; otherwise `LUI rd, %hi(v)` and `ADDI rd, rd, %lo(v)` | 1 or 2 |
| `LA rd, x` | `AUIPC rd, %hi(d)` and `ADDI rd, rd, %lo(d)`, where *d* = wrap27(*x* − the address of the `AUIPC`) | 2 |

`LI` accepts only a number, never a label, so its size is known before any label is resolved. `LA` accepts any value and loads it relative to `pc`, so the code does not depend on where it is loaded.

In `CALL L` and `J L`, *L* is a target (§10.4). In the branch pseudo-instructions (`BEQ` … `BGE`), the target replaces *L* in the expansion and `+1` is the fall-through offset.

## 10.7 Directives

| Directive | Effect |
|-----------|--------|
| `.org` *n* | Set the location counter to the number *n*. |
| `.align` | Emit zero trytes until the location counter is a multiple of 3. |
| `.space` *n* | Emit *n* zero trytes; *n* is a non-negative number. |
| `.tryte` *v*, … | Emit each value as one tryte, in ±9 841. |
| `.word` *v*, … | Emit each value as one word, 3 trytes, least significant first ([§3.2](03-memory-model.md#32-multi-tryte-values)). |
| `.octet` *v*, … | Emit each value as 1 octet ([§6.2](06-binary-extension.md#in-memory)). |
| `.o16` *v*, … | Emit each value as 2 octets, least significant first. |
| `.o32` *v*, … | Emit each value as 4 octets, least significant first. |
| `.ascii` "*s*", … | Emit the octets of each string. |
| `.asciz` "*s*", … | As `.ascii`, followed by a 0 octet after each string. |
| `.entry` *v* | Make *v* the entry point. At most one `.entry` is allowed. |

An octet directive of *n* bits accepts values in −2ⁿ⁻¹ … 2ⁿ − 1 and emits the value modulo 2ⁿ, as an octet store does ([§6.9](06-binary-extension.md#69-octet-loads-and-stores)). Directives that emit data have no alignment requirement.

## 10.8 Assembling a program

The output is a `TRIUNE-IMAGE 1` file ([§9.5](09-platform.md#95-program-images)). Each run of consecutive trytes becomes a `segment`.

The **entry point** is the value of `.entry` if there is one; otherwise the address of the label `_start`. A program with neither is rejected.

An assembler MUST reject a program, with the line of the error, if it contains:

- an unknown mnemonic or directive, or the wrong number or kind of operands;
- a label defined twice, a label used but never defined, or a label spelled like a register;
- a value that does not fit its field, or a target out of range or not a multiple of 3;
- an instruction at an address that is not a multiple of 3;
- two statements that emit the same tryte;
- an entry point that is not a multiple of 3.

## 10.9 Example (informative)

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

## 10.10 Open questions

All of these are planned for milestone M2, together with the object format ([ADR-0017](../docs/adr/0017-object-format.md)):

- Sections and relocations.
- A syntax for character literals such as `'a'`.
- Named constants (`.equ`) and arithmetic expressions on labels.
- Macros and file inclusion.
