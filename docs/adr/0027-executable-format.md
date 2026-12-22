# ADR-0027: Store programs for Triune OS as binary executables of tryte pairs, with text and data on separate pages

- **Status:** Accepted; [ADR-0083](0083-shared-libraries.md) changes the format: version 2, with constants on pages of their own and shared libraries
- **Date:** 2026-12-09
- **Affects:** spec chapter 12, TLD, `tisa`, Triune OS

## Context

Phase 2 of milestone M4 prepares the toolchain for Triune OS ([roadmap](../architecture/roadmap.md#m4-triune-os)). The kernel will load programs from the file system and run each in its own address space, as the M3 demo does with programs built into it.

The only program format today is the `TRIUNE-IMAGE 1` text file ([spec §9.5](../../spec/09-platform.md#95-program-images)), which TVM loads. It suits a loader written in Rust. It does not suit a kernel:

- **Text is slow and large to parse in the kernel.** Every word must be read as a number in one of three notations.
- **It has no permissions.** A kernel must map code read-only and executable, and data writable but not executable ([§8.7](../../spec/08-virtual-memory.md#87-permissions)). An image lists segments, not what they hold.
- **It has no `.bss`.** RAM starts as zeros, so an image never writes `.bss`, and its size is lost. A kernel must know it, to map zeroed pages and to place the heap after it.
- **Code and data can share a page.** §12.4 places `.data` at the next multiple of 24 after `.rodata`. A page cannot be both read-only and writable.

A file in Triune OS is a stream of octets ([ADR-0003](0003-posix-and-binary-interop.md)), but code is made of trytes in −9 841 … 9 841. So an executable needs a way to write trytes as octets.

## Decision

### The format

A **TRIUNE executable** is a file of octets. It is read as a sequence of trytes, each written as a **tryte pair**: 2 octets, a little-endian two's-complement integer in −9 841 … 9 841. This is the encoding of disk images ([§9.8](../../spec/09-platform.md#disk-images)).

The file holds a header of 8 words (24 trytes, 48 octets), then the trytes of the text segment, then those of the data segment. Each word is 3 trytes, least significant first ([§3.2](../../spec/03-memory-model.md#32-multi-tryte-values)).

| Word | Field | Value |
|-----:|-------|-------|
| 0 | `magic` | the trytes 84, 88, 69 (`T`, `X`, `E` in ASCII), so the word `0h3M037033` (= 26733745929) |
| 1 | `version` | 1 |
| 2 | `entry` | the initial `pc` |
| 3 | `text_base` | the address of the text segment |
| 4 | `text_size` | its size in trytes |
| 5 | `data_base` | the address of the data segment |
| 6 | `data_size` | the size in trytes of its initialized part |
| 7 | `bss_size` | the size in trytes of zeros that follow it |

- The **text segment** holds `.text` and `.rodata`. A loader maps it readable and executable, not writable.
- The **data segment** holds `.data`, then `bss_size` trytes of zeros for `.bss`. A loader maps it readable and writable, not executable.

A reader MUST reject a file if:

- the `magic` or the `version` differs, or the file is shorter than its header;
- its length is not exactly 48 + 2 × (`text_size` + `data_size`) octets;
- an octet pair is not a tryte;
- a size is negative, or `text_size` is 0;
- `text_base` or `data_base` is not a multiple of 2187, the size of a page ([§8.2](../../spec/08-virtual-memory.md#82-pages));
- `text_base` is less than 2187, so that page 0 is never mapped and a null pointer faults;
- `data_base` is less than `text_base` + `text_size`;
- the last address of the data segment, `data_base` + `data_size` + `bss_size` − 1, is not a valid virtual address ([§8.3](../../spec/08-virtual-memory.md#83-virtual-addresses));
- `entry` is not a multiple of 3 inside the text segment.

### Linking an executable

A linker writes an executable instead of an image when asked; TLD takes `--exec`. The layout of §12.4 changes in two places:

- The origin MUST be a multiple of 2187. The default, `0h1000` (= 19683), is one: page 9.
- After `.rodata` the linker moves to the next multiple of 2187, the data base, so that the text and data segments never share a page. `.data` and `.bss` follow from there as before.

The text segment runs from the origin to the end of `.rodata`. The data segment starts at the data base: its initialized part runs to the end of `.data`, and its zeros to the end of `.bss`. Gaps that alignment leaves inside a segment are written as zeros. A program with no `.data` and no `.bss` has an empty data segment.

Where the program lives in a process, the stack, the heap and the arguments are Triune OS's choices. They belong to phase 3, not to the format.

### `volatile` in Tri-C

`tricc` accepts `volatile` and ignores it. It never merges or moves a load or a store, but its dead-code elimination removes a load whose value is unused. This phase stops that: `tricc` keeps every load and every store, so every access the source makes through a pointer reaches memory, in order. That is what a kernel needs for device registers, without tracking `volatile` in the type system. The README says so and a test checks it.

## Alternatives considered

### Load `TRIUNE-IMAGE 1` text in the kernel

No new format, and one a person can read. But the kernel would carry a parser for three notations, and still lack permissions and the size of `.bss`.

### One octet per tryte, as the Binary-in-Ternary model stores octets

BiT stores an octet in a tryte ([ADR-0008](0008-octet-per-tryte-binary-storage.md)), not a tryte in an octet. A tryte needs more than 8 bits: 3⁹ = 19 683 values. Two octets hold it; the tryte pair is also what disk images use, so one routine serves both.

### A header of octets, as ELF has

An ELF-like header of 32-bit fields would read naturally on a binary host. But the kernel reads the header into words; a header of trytes is read with the same routine as the rest of the file, and its fields can hold any word.

### More than two segments, as ELF's program headers allow

A list of segments with flags is more general. A program for Triune OS needs exactly two kinds of memory. A fixed header with two segments keeps the loader short, and a later version can add more.

### Page-align `.rodata` too, and map it without execute

Read-only data would then not be executable, which RISC-V systems do. It costs up to one page per program and a third segment. It is left for a later version.

## Consequences

- The kernel's loader reads 8 words, checks them, and maps two segments. Its rules are checked by `tisa`'s reader, which the tests and later tools share.
- An executable is not text: to look inside one, a person needs a tool. TLD can still write an image of the same program, for TVM's minimal environment.
- Each program wastes on average half a page between its segments.
- TVM does not run executables: they are for Triune OS. A test links an executable and checks its header and segments.
