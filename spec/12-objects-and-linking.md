# 12. Objects and Linking

**Status:** Draft

This chapter defines the **TRIUNE object**, the output of assembling one source file without fixing its addresses, and how a **linker** such as `tld` combines objects into a program image ([§9.5](09-platform.md#95-program-images)). It does not change the architecture. The decisions are recorded in [ADR-0017](../docs/adr/0017-object-format.md) and [ADR-0021](../docs/adr/0021-text-objects-and-fixed-layout.md).

## 12.1 Contents of an object

An object holds:

- up to four **sections**, `.text`, `.rodata`, `.data` and `.bss`, each with a size in trytes, an alignment and, except `.bss`, its contents;
- **symbols**: the labels it defines, local or global, and the external symbols it uses;
- **relocations**: fields whose value depends on an address that is known only after linking;
- optionally, an **entry point**.

A **section-relative address** is a section of the object and an offset in it. Every label of an object has one. An **absolute symbol**, defined by `.equ` ([§10.7](10-assembly-language.md#107-directives)), has a number instead.

## 12.2 Text format

An object is ASCII text, read line by line. Files use the extension `.tob`. A `#` starts a comment that runs to the end of the line. Blank lines are ignored. Numbers use any notation of [§1.4](01-data-types.md#14-textual-notation).

| Line | Meaning |
|------|---------|
| `TRIUNE-OBJECT 1` | the header; it MUST be the first non-blank, non-comment line |
| `section` *name* *size* *align* | starts a section of *size* trytes, aligned to *align* |
| `t` *value* … | one tryte per value, at the next offsets of the current section |
| `w` *value* … | one word per value, 3 trytes each, least significant first |
| `z` *n* | *n* zero trytes |
| `symbol` *name* `local` or `global` *section* *offset* | a label |
| `symbol` *name* `global` `abs` *value* | an absolute symbol |
| `extern` *name* | a symbol used but not defined here |
| `reloc` *section* *offset* *kind* *target* *addend* | a relocation (§12.3) |
| `entry` *target* *addend*, or `entry abs` *value* | the entry point |

A *target* is a symbol name, or a section name for an address in this object's own section. Section names begin with `.` and labels cannot, so the two never clash.

A reader MUST reject an object if:

- the header is missing, or a line has an unknown keyword or the wrong number of values;
- a section is named twice, or its name is not one of the four;
- its alignment does not divide 24;
- `t`, `w` or `z` lines appear before the first `section`, or in `.bss`;
- a section's contents are longer than its size (shorter contents are padded with zeros);
- a symbol is defined twice, or is both defined and `extern`;
- a relocation or a symbol names a section the object does not have, or an offset outside it;
- it has two `entry` lines.

## 12.3 Relocations

A relocation names a field at an offset of a section, a **kind**, a target and an addend. Once addresses are known, let *S* be the target's address plus the addend, and *P* the address of the field. The kind says which field is written and with what:

| Kind | Field at *P* | Value |
|------|--------------|-------|
| `word` | a word, 3 trytes | *S* |
| `o32` | 4 octets | *S*, which MUST be in −2³¹ … 2³² − 1, modulo 2³² |
| `o64` | 8 octets | *S* modulo 2⁶⁴ |
| `i15` | the `imm15` of an I- or S-format instruction | *S* |
| `u18` | the `imm18` of a U-format instruction | *S* |
| `hi` | the `imm18` of a U-format instruction | `%hi`(*S*) |
| `lo` | the `imm15` of an I- or S-format instruction | `%lo`(*S*) |
| `pcrel` | the `AUIPC` at *P* and the I- or S-format instruction at *P* + 3 | `%hi`(*d*) and `%lo`(*d*), where *d* = wrap27(*S* − *P*) |
| `jal` | the offset of a `JAL` | (*S* − *P*) / 3 |
| `b3n`, `b3z`, `b3p` | the negative, zero or positive offset of a `B3` | (*S* − *P*) / 3 |

`%hi` and `%lo` are those of [§10.4](10-assembly-language.md#104-operands). For `jal` and the `b3` kinds, *S* MUST be a multiple of 3. A linker MUST report an error if a value does not fit its field. It MUST NOT change any other field of an instruction.

> **Note.** These are exactly the fields an assembler can leave open: a data directive with a label, `%hi` or `%lo` of a label, a label as an immediate, `LA`, and a branch or jump to a label in another section or file.

## 12.4 Linking

A linker combines objects, given in order, into a program image.

**Layout.** The linker places the output sections `.text`, `.rodata`, `.data` and `.bss`, in that order:

- `.text` starts at `0h1000` (= 19683), the start of RAM in the minimal environment ([§9.2](09-platform.md#92-memory-map)), unless the linker is given another **origin**. A kernel of the full platform, for example, is linked with origin `0h2000` (= 39366), the start of the kernel region ([§9.7](09-platform.md#97-memory-map-of-the-full-platform)). `.text` starts at the first multiple of its alignment at or after the origin.
- Each later output section starts at the first multiple of 24 at or after the end of the previous one.
- Within an output section, the objects' sections of that name follow in the order the objects were given. Each starts at the first multiple of its own alignment at or after the end of the previous one.

**Symbols.** A global symbol MUST be defined by at most one object. Every `extern` symbol MUST be defined as global by some object. Local symbols are seen only by their own object.

**Relocations.** The linker applies every relocation of every object (§12.3).

**Entry point.** Exactly one object MUST have an entry point. It MUST be a multiple of 3.

**Output.** The image's entry is the entry point. Its segments hold the contents of `.text`, `.rodata` and `.data`. `.bss` is not written: RAM starts as zeros ([§9.3](09-platform.md#93-reset-state)).

> **Rationale.** A fixed layout needs no linker script. `.text` is aligned only as much as its contents require, so a program whose code needs alignment 3 starts exactly at the start of RAM, as images assembled from one file always have ([ADR-0021](../docs/adr/0021-text-objects-and-fixed-layout.md)).

## 12.5 Example (informative)

The program in [tas/examples/linked](../tas/examples/linked/) has two files. `main.s` calls `print`, which `print.s` defines and exports with `.global`. `print` counts its calls in `calls`, a 4-octet counter in `.bss`. Assembled with `tas -c`, `print.s` gives this object:

```
TRIUNE-OBJECT 1
section .text 33 3
w 0h67Z1       #     0  ADDI a2, a1, 0
w 0h56Z1       #     3  ADDI a1, a0, 0
w 0h105Z1      #     6  ADDI a0, zero, 1
w 0h20AZ1      #     9  ADDI a5, zero, 2
w 0h91         #    12  ECALL
w 0hB52        #    15  AUIPC t0, 0
w 0hBBZ1       #    18  ADDI t0, t0, 0
w 0hBC74       #    21  LO32U t1, 0(t0)
w 0h1CCZ1      #    24  ADDI t1, t1, 1
w 0hBCS4       #    27  SO32 t1, 0(t0)
w 0h1042       #    30  JALR zero, ra, 0
section .bss 4 4
symbol calls global .bss 0
symbol print global .text 0
reloc .text 15 pcrel .bss 0
```

The `AUIPC`/`ADDI` pair at offset 15 is `LA t0, calls`. The assembler cannot fill it in, because the distance from the code to `.bss` is known only after linking, so it leaves zeros and a `pcrel` relocation. Linking `main.tob` and then `print.tob` places the sections as follows:

| Section | Object | Size | Address |
|---------|--------|-----:|--------:|
| `.text` | `main.tob` | 39 | 19 683 |
| `.text` | `print.tob` | 33 | 19 722 |
| `.rodata` | `main.tob` | 26 | 19 776, the first multiple of 24 after 19 755 |
| `.bss` | `print.tob` | 4 | 19 824, the first multiple of 24 after 19 802 |

The relocation's field is at *P* = 19 722 + 15 = 19 737 and its target is *S* = 19 824, so *d* = 87. `%hi`(87) = 0 and `%lo`(87) = 87, and the linker writes `AUIPC t0, 0` and `ADDI t0, t0, 87`.

## 12.6 Open questions

- A linker script, or an equivalent, to place a kernel at chosen addresses (milestone M3).
- Symbols defined by the linker, such as the end of `.bss` for a heap.
- Libraries: archives of objects from which the linker takes only what is used.
