# ADR-0017: Define a TRIUNE object format and link into program images

- **Status:** Proposed
- **Date:** 2026-12-09
- **Affects:** spec chapter 9 and a future chapter on the object format, assembler, linker, C compiler

## Context

The assembler turns one source file into a complete program image ([§9.5](../../spec/09-platform.md#95-program-images)), with every address resolved. A C program is compiled one file at a time and linked with a start-up file and library routines, so the toolchain needs **relocatable objects**: code and data whose final addresses are not yet known, symbols that other files define, and records saying which fields to patch once addresses are known.

Binary platforms use formats such as ELF for this. Their fields assume octet-addressed memory, binary addresses and binary instruction encodings.

## Decision

TRIUNE defines **its own object format**, specified in the specification like the program image:

- An object holds **sections** (at least code, read-only data, data and zero-initialized data), each a sequence of trytes.
- It holds a **symbol table**: names, the section and offset of each defined symbol, whether it is local or global, and the undefined symbols it refers to.
- It holds **relocations**. Each one names a field, a symbol plus an addend, and a kind. The kinds match what the assembler can express: branch and jump offsets, `%hi` and `%lo` ([chapter 10](../../spec/10-assembly-language.md)), absolute words, and 8-octet pointers ([ADR-0015](0015-c-data-model.md)).
- The **linker** combines objects and produces a TRIUNE program image of chapter 9. It may extend that format if a compiled program needs something the image cannot say.

The encoding (text or trytes), the exact relocation kinds and the names of the linker and its file extensions are left to the chapter that specifies the format.

## Alternatives considered

### An adapted ELF

ELF is familiar, and its tools and documentation are known. But its sizes and offsets count octets, its addresses are unsigned binary integers, and its relocation types describe binary instruction fields. An "ELF for TRIUNE" would keep the structure and redefine most fields, so readers would have to unlearn ELF to read it.

### No linker: compile whole programs

A compiler could read every C file at once and emit one assembly file, which the assembler turns into an image. That avoids an object format, but it rules out separately compiled libraries and linking C with hand-written assembly in separate files.

## Consequences

- The object format can be as small and readable as the program image, which suits the project's teaching purpose.
- The assembler gains an object output, and the toolchain gains a linker. Both are new work in milestone M2.
- Tools written for ELF (`objdump`, `readelf`, `nm`) cannot read TRIUNE objects. The toolchain needs its own.
- Spec §9.5 no longer has to be replaced for compiled programs: the image stays the format of a loadable program.
