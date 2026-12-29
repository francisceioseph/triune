# ADR-0124: A compiler of a small C on Triune OS

- **Status:** Accepted
- **Date:** 2026-12-28
- **Affects:** `/bin/cc`, `/usr/include`; the modules `CSource`, `CTree`, `CParser` and `CCompiler`; [os/README.md](../../os/README.md)

## Context

[ADR-0123](0123-assembler-and-linker-on-triune-os.md) gave Triune OS an assembler and a linker. With a compiler the machine can make its own programs from C, and the headers and the library that they need are there already.

`tricc` is 13 000 lines of Rust, with a form between the tree and the code, and a register allocator. A second compiler is worth having if it is much smaller, so that one can read it.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**`cc` is a new compiler in TObjC,** not a translation of `tricc`. It reads the program once and gives the assembly of each function to `TOAssembler` as soon as the function ends. The linker is a module too, so nothing passes through files.

| Module | Work |
|--------|------|
| `CSource` | tokens and the whole preprocessor |
| `CTree` | types, symbols and the tree of a function |
| `CParser` | declarations, expressions, conversions, constants |
| `CCompiler` | the code |

**The language is Tri-C without these parts,** which `cc` refuses with a message:

- real numbers, except in declarations;
- bit-fields;
- structures by value as arguments and results;
- compound literals;
- wide strings;
- a designator of more than one part, such as `.a.b = 1`.

What it takes means the same as in `tricc`: [spec chapter 11](../../spec/11-c-abi.md) has the types, the calls and the extensions `__trit`, `__tryte` and `__tword`. So its objects and those of `tricc` can be linked together. It does not check `const`.

**The code is simple.** An expression leaves its value in `a0`, and a side that needs no work of its own is loaded straight into `t0`. The nine locals used most, counted by the loops they are in, live in `s1` to `s9`. A `switch` is a search in which one `B3` finds the middle case, the cases below it and those above it.

**The options are those of Unix:** `cc [-cgES] [-D NAME[=TEXT]]... [-I FOLDER]... [-o OUTPUT] FILE...`. Files may be C, assembly and objects. It always links with the shared C library.

**The headers are in `/usr/include`:** those of the C library, and those of the compiler.

**Two compilers check each other.** Tests make the same programs with both and compare what they write. The programs are written for that, or made at random; a part of the C library is among them.

## Alternatives considered

### Run `tricc` on TRIUNE

It is Rust, for which no compiler makes TISA code.

### Port a small C compiler that exists

It would need a new code generator and Tri-C's types, and somebody else's program is a harder text to teach from.

### All of Tri-C

Real numbers and structures by value would add about half as much code again. No program that was tried needs them but the library itself. They can come when one does.

## Consequences

- Positive: C programs are written, compiled and run on the machine, also with `make`. `kilo` and zForth, which others wrote, compile, and zForth made there runs its whole core.
- Positive: the compiler is 5 300 lines, and a chapter of a course can follow it.
- Negative: the code is slower than that of `tricc`: 1.3 times the instructions for a sieve, a recursion and a loop of sums.
- Negative: it takes time and memory. A small program takes some 40 million instructions, 40 seconds of the machine's own time, and `kilo`, of 1300 lines, needs 2 million trytes.
- Negative: the programs and libraries grow by some 447 000 octets, to 4 217 218. They are in `libtisa`, which few programs load.
- Negative: a change to Tri-C may have to be made twice.
