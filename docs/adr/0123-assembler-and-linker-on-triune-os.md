# ADR-0123: An assembler and a linker on Triune OS

- **Status:** Accepted
- **Date:** 2026-12-28
- **Affects:** `/bin/tas`, `/bin/tld`, `/usr/lib/crt0.tob`, `/usr/lib/libc.sym`; the modules `Objects`, `Assembler` and `Linker`; [os/README.md](../../os/README.md)

## Context

Every program of Triune OS is built outside of it, by Rust tools. The machine cannot make a program for itself. The first step to that is an assembler and a linker; a compiler of a small C comes after them.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**The same language and the same files.** `tas` reads the assembly of [spec chapter 10](../../spec/10-assembly-language.md) and writes the objects of [chapter 12](../../spec/12-objects-and-linking.md). `tld` reads them and writes the programs of [§12.6](../../spec/12-objects-and-linking.md#126-executables). No format is new.

**The result is the same, octet by octet,** as that of `tas -c` and `tld --exec --gc-sections` in Rust. Tests assemble the conformance suite, the firmware, the start of the kernel and the C library's assembly with both, and link a C program with both. The messages for errors are the same too.

**They are written in TObjC,** as [ADR-0101](0101-tobjc-unless-critical.md) wants, over the module `TISA` of [ADR-0122](0122-tisa-explorer-and-logic-lab.md). The three new modules are in `/lib/libtisa`.

**They do less than the Rust tools.** `tas` makes objects only, never images. `tld` makes programs only, never images or libraries, and always leaves out what the program does not reach. The kernel and the firmware are still built outside.

**Options are those of Unix.** `tas [-g] [-o OBJECT] FILE` writes to standard output without `-o`. `tld [-l LIBRARY]... [-t ADDRESS] [-o PROGRAM] OBJECT...` writes `a.out` without it. `-l libc` reads `/usr/lib/libc.sym`, the names of the library and their addresses, which `tld --symbols` in Rust writes.

**A program is complete with two files of the system.** `/usr/lib/crt0.tob` starts it, and `/usr/lib/libc.sym` says where the C library is:

```sh
tas -o hello.tob hello.s
tld -l libc -o hello hello.tob /usr/lib/crt0.tob
```

**A value is a word.** The Rust assembler counts with 128 bits. This one refuses a number or a result past ±3812798742493, except for a number that `.o64` writes.

## Alternatives considered

### Compile the Rust tools for TRIUNE

No Rust compiler makes TISA code. A back end for one is a project of its own.

### An object format of octets

It would be faster to read and smaller. But two formats need two readers and two writers, and one could no longer look at an object with `cat`.

### Only one tool that assembles and links

Shorter for one file. A compiler and `make` need them apart.

## Consequences

- Positive: Triune OS makes its own programs, and the tests hold two implementations of chapters 10 and 12 against each other. They found an error in the Rust linker at once: it refused `%lo` in the loads and stores of real numbers.
- Negative: the programs and libraries grow by some 260 000 octets, to 3 770 180. Only the programs that use `libtisa` load them.
- Negative: a change to either chapter is now made twice.
- Negative: it is slow. A guest assembles some 55 000 octets of source in about 150 million instructions, two and a half minutes of the machine's own time.
- Negative: a program linked there must be linked again when the C library changes, as [ADR-0083](0083-shared-libraries.md) says of all programs. The system disk always has the names of its own library.
