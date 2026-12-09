# ADR-0021: Write objects as text and link them with a fixed layout

- **Status:** Proposed
- **Date:** 2026-12-09
- **Affects:** spec chapters 9 and 12, assembler, linker, C compiler

## Context

[ADR-0017](0017-object-format.md) defined what a TRIUNE object holds: sections, symbols and relocations. It left four questions to the chapter that specifies the format: how an object is encoded, which relocation kinds exist, how the linker places sections, and what the tools are called.

## Decision

- **Encoding.** An object is a text file, `TRIUNE-OBJECT 1`, in the style of the program image of [§9.5](../../spec/09-platform.md#95-program-images): one record per line, with `section`, `t`/`w`/`z`, `symbol`, `extern`, `reloc` and `entry` lines. Its extension is `.tob`.
- **Relocation kinds.** There is one kind for each field the assembler can leave open: a word, 32 or 64 bits of octets, a 15- or 18-trit immediate, `%hi` and `%lo`, the `AUIPC`/`ADDI` pair of `LA`, a `JAL` offset, and each of the three `B3` offsets.
- **Layout.** The linker places `.text`, `.rodata`, `.data` and `.bss` in that order. `.text` starts at the beginning of RAM, `0h1000` (= 19683). Each later section starts at the next multiple of 24. Within an output section, the objects' sections follow in command-line order, each at a multiple of its own alignment. There is no linker script.
- **Entry point.** An object records an entry point when its source has `.entry` or defines `_start`. A linked program must have exactly one.
- **Tools.** The linker is `tld`, a crate of the Cargo workspace. The object format is read and written by `tisa::object`, shared by `tas` and `tld`. `tas FILE.s` still writes an image; `tas -c FILE.s` writes an object.

## Alternatives considered

### Objects as trytes

A compact encoding would be closer to a production format. But the readers of this project would need a tool to see what an object holds, while a text object can be read, and even written, by hand, like the image.

### A linker script

A script would let a program choose its own layout, as an operating system kernel will need in milestone M3. It would also be one more language to specify now. The fixed layout is enough for programs in the minimal environment, and a script can be added later without changing objects.

### Aligning `.text` to 24

Starting every section at a multiple of 24 would be uniform. But RAM starts at 19 683, which is odd, so `.text` would move away from the start of RAM and the images of milestone M1, including the one in §9.5, would change. `.text` is aligned only to what its contents ask for, and a program whose code needs no larger alignment starts exactly at `0h1000`.

## Consequences

- Objects and images share a style, and both can be read without tools.
- `tas` depends on `tld` to write images, so a one-file program and a linked one are laid out by the same code.
- Text objects are larger than a binary encoding would be. This does not matter at the sizes TVM runs.
- Linking cannot place code at a chosen address. Milestone M3 will need a linker script or an equivalent.
