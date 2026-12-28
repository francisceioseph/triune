# 12. Objects and Linking

**Status:** Draft

This chapter defines the **TRIUNE object**, the output of assembling one source file without fixing its addresses, and how a **linker** such as `tld` combines objects into a program image ([§9.5](09-platform.md#95-program-images)). It does not change the architecture. It also defines the **executable** that a linker writes for Triune OS (§12.6). The decisions are recorded in [ADR-0017](../docs/adr/0017-object-format.md), [ADR-0021](../docs/adr/0021-text-objects-and-fixed-layout.md), [ADR-0027](../docs/adr/0027-executable-format.md) and [ADR-0040](../docs/adr/0040-sections-collection-and-method-pruning.md).

## 12.1 Contents of an object

An object holds:

- **sections**, each with a name, a size in trytes, an alignment and, except in `.bss`, its contents;
- **symbols**: the labels it defines, local or global, and the external symbols it uses;
- **relocations**: fields whose value depends on an address that is known only after linking;
- optionally, an **entry point**;
- optionally, **source lines**: which line of which file the instructions come from.

A section's name is its **kind**, one of `.text`, `.rodata`, `.data` and `.bss`, optionally followed by `.` and a **suffix** spelled like a label ([§10.2](10-assembly-language.md#102-tokens)): `.text` and `.text.main` are both sections of kind `.text`. The kind says what the old four names said: whether the section has contents, and where it is placed (§12.4). "In `.bss`" means in a section of kind `.bss`.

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
| `file` *path* | a source file; files are numbered from 0 in the order of these lines |
| `line` *section* *offset* *file* *line* | the instructions from *offset* to the next `line` of the section come from this line of this file; line 0 says that their source is not known |

A *path* is one word: a blank, `#`, `%`, and every octet that is not printable ASCII is written as `%` and two hexadecimal digits, so `a b.c` is `a%20b.c`. The `line` lines of a section are in order of their offsets.

A *target* is a symbol name, or a section name for an address in this object's own section. Section names begin with `.` and labels cannot, so the two never clash.

A reader MUST reject an object if:

- the header is missing, or a line has an unknown keyword or the wrong number of values;
- a section is named twice, or its name is not a kind, optionally followed by `.` and a suffix spelled like a label;
- its alignment does not divide 24;
- `t`, `w` or `z` lines appear before the first `section`, or in `.bss`;
- a section's contents are longer than its size (shorter contents are padded with zeros);
- a symbol is defined twice, or is both defined and `extern`;
- a relocation, a symbol or a `line` names a section the object does not have, or an offset outside it;
- a `line` names a file the object does not have;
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
- Within an output section, the objects' sections of that kind follow in the order the objects were given and, within an object, in file order. Each starts at the first multiple of its own alignment at or after the end of the previous one.

**Symbols.** A global symbol MUST be defined by at most one object. Every `extern` symbol MUST be defined as global by some object. Local symbols are seen only by their own object.

**Relocations.** The linker applies every relocation of every object (§12.3).

**Entry point.** Exactly one object MUST have an entry point. It MUST be a multiple of 3.

**Removing unused sections.** When asked, a linker MAY leave out every section that is not **reachable**, as if no object held it. The section that holds the entry point is reachable. A section is reachable if a reachable section has a relocation whose target is in it: a symbol it defines, or the section itself by name. An absolute target reaches nothing. The rules on symbols above apply to every object given, before any section is left out.

> **Rationale.** A compiler that gives each function and each item of data its own section lets the linker leave out what a program never uses, without archives ([ADR-0040](../docs/adr/0040-sections-collection-and-method-pruning.md)). Checking symbols first keeps a program's errors the same whether or not it is collected.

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

## 12.6 Executables

A **TRIUNE executable** is a program for Triune OS, or a **shared library** that programs use. A linker writes one instead of an image when asked; the kernel loads it from a file.

### Format

The file is a sequence of octets, read as trytes. Each tryte is a **tryte pair**: 2 octets, a little-endian two's-complement integer in −9 841 … 9 841, as in disk images ([§9.8](09-platform.md#disk-images)). The file holds a header of 28 words (84 trytes, 168 octets), then the trytes of the text, of the constants and of the data. Each word is 3 trytes, least significant first ([§3.2](03-memory-model.md#32-multi-tryte-values)).

| Word | Field | Value |
|-----:|-------|-------|
| 0 | `magic` | the trytes 84, 88, 69, which are `T`, `X` and `E` in ASCII: the word `0h3M037033` (= 26733745929) |
| 1 | `version` | 2 |
| 2 | `stamp` | 0 for a program; for a library, its **stamp**, below |
| 3 | `entry` | the initial `pc` of a program; 0 for a library |
| 4 | `text_base` | the address of the text segment |
| 5 | `text_size` | its size in trytes |
| 6 | `rodata_base` | the address of the constants |
| 7 | `rodata_size` | their size in trytes |
| 8 | `data_base` | the address of the data segment |
| 9 | `data_size` | the size in trytes of its initialized part |
| 10 | `bss_size` | the number of zero trytes that follow it |
| 11 | `uses` | how many libraries it uses, 0 … 4 |
| 12 … 27 | `library` | 4 words for each of them, then zeros |

- The **text segment** holds `.text`. A loader MUST map it readable and executable, and not writable ([§8.7](08-virtual-memory.md#87-permissions)).
- The **constants** are `.rodata`. A loader MUST map them readable, and neither writable nor executable.
- The **data segment** holds `.data`, then `bss_size` zero trytes for `.bss`. A loader MUST map it readable and writable, and not executable.

A reader MUST reject a file if:

- it is shorter than the header, or `magic` or `version` differs;
- its length is not exactly 168 + 2 × (`text_size` + `rodata_size` + `data_size`) octets;
- an octet pair is not in −9 841 … 9 841;
- a size is negative, or `text_size` is 0;
- `text_base`, `rodata_base` or `data_base` is not a multiple of 2187, the size of a page ([§8.2](08-virtual-memory.md#82-pages));
- `text_base` is less than 2187;
- `rodata_base` is less than `text_base` + `text_size`, or `data_base` less than `rodata_base` + `rodata_size`;
- `data_base` + `data_size` + `bss_size` − 1 is not a valid virtual address ([§8.3](08-virtual-memory.md#83-virtual-addresses));
- it is a program, and `entry` is not a multiple of 3, or not in `text_base` … `text_base` + `text_size` − 1;
- it is a library, and `entry` is not 0;
- `uses` is not in 0 … 4.

> **Rationale.** Page 0 is never part of a program, so a null pointer faults. The segments never share a page, so each page has one set of permissions.

### Shared libraries

A shared library is linked at fixed addresses, and a program that uses it is linked with those addresses. Nothing is changed when they are loaded.

Each library that an executable uses takes 4 words of its header. The first three hold the library's name: one character in each tryte, then zeros up to 9 trytes. A name has 1 … 9 characters, each in 33 … 126 and none of them `/` (47). The fourth word is the stamp that the library MUST have, and is not 0.

The **stamp** of a library is a number made from what its file holds. Let *t*₀, *t*₁, … be the trytes of the file, with the three of the field `stamp` taken as 0. Start with *s* = 0 and, for each tryte in order, let *s* be the word that is equal to 1 000 001 *s* + *t* modulo 3²⁷. The stamp is the last *s*, or 1 if that is 0.

A loader MUST NOT run a program unless every library in its header is there, has that stamp in its header, and does not overlap the program or another library. It MAY trust the stamp in the library's header without computing it.

A program's header MUST list every library that it uses, and every one that those use. The stamp of a library covers the stamps in its own header, so a loader need only look at the program's.

> **Rationale.** An address in a program is right only for the very library it was linked with, so the check is for that library and not for a version that a person writes down. As 1 000 001 is not a multiple of 3, two files that differ in one tryte have different stamps ([ADR-0083](../docs/adr/0083-shared-libraries.md)).

### Linking an executable

The layout of §12.4 applies, with two changes:

- The origin MUST be a multiple of 2187. The default, `0h1000` (= 19683), is page 9.
- After `.text`, and again after `.rodata`, the linker moves to the first multiple of 2187 at or after the end of the segment: the **constants base** and the **data base**. `.rodata`, `.data` and `.bss` are then placed as §12.4 says, from there.

The segments are:

| Segment | From | To |
|---------|------|----|
| text | the origin | the end of `.text` |
| constants | the constants base | the end of `.rodata`, or the constants base if there is none |
| data, initialized part | the data base | the end of `.data`, or the data base if there is none |
| data, zeros (`bss_size`) | the end of the initialized part | the end of `.bss`, or of the initialized part if there is none |

Gaps that alignment leaves inside a segment are written as zeros.

**With libraries.** A program may be linked with shared libraries. An `extern` symbol that no object defines is then the global symbol of that name in a library. If an object and a library both define it, the program uses the object's, and the library goes on using its own. Two of the libraries MUST NOT define the same symbol.

**Linking a library.** No object may have an entry point, and no global symbol may be one of a library that it uses. No section is left out, and every global symbol can be used by programs.

**Example.** A program of 30 trytes of `.text`, 10 of `.rodata`, 6 of `.data` and 100 of `.bss`, with every alignment 3, is linked at the default origin.

| Section | Start | End |
|---------|------:|----:|
| `.text` | 19 683 | 19 713 |
| `.rodata` | 21 888, the first multiple of 24 at or after the constants base 21 870 (page 10) | 21 898 |
| `.data` | 24 072, the first multiple of 24 at or after the data base 24 057 (page 11) | 24 078 |
| `.bss` | 24 096 | 24 196 |

The header holds `text_base` 19 683, `text_size` 30, `rodata_base` 21 870, `rodata_size` 28, `data_base` 24 057, `data_size` 21 and `bss_size` 118. The file has 326 octets.

## 12.7 Open questions

- A linker script, or an equivalent, to place a kernel at chosen addresses (milestone M3).
- Symbols defined by the linker, such as the end of `.bss` for a heap.

## 12.8 Maps

A **map** says which names and source lines the addresses of a linked program have. A linker writes one beside the program when asked. It is for a debugger: neither the machine nor Triune OS reads it, and a program is the same with and without one.

A map is ASCII text. Files use the extension `.map`. Addresses are those where the program was linked.

| Line | Meaning |
|------|---------|
| `TRIUNE-MAP 1` | the header; it MUST be the first line |
| `symbol` *address* *name* | a global label |
| `symbol` *address* *name* *file* | a local label, and the first file of its object; without *file* if the object has none |
| `file` *path* | a source file, numbered and written as in an object (§12.2) |
| `line` *address* *file* *line* | the instructions from *address* to that of the next `line` come from this line of this file; line 0 says that their source is not known |

The lines of each kind are in order of their addresses. A linker MAY leave out labels that a compiler made for its own use.

> **Rationale.** A map apart keeps executables small: the maps of the programs of Triune OS are about as large as the programs. Who debugs runs the machine from outside, and has the files that made it ([ADR-0119](../docs/adr/0119-names-and-lines-for-a-debugger.md)).
