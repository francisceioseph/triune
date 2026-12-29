# ADR-0119: Names and lines for a debugger, in a map beside the program

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** spec §10.7, §12.1, §12.2, new §12.8; `tas`, `tld`, `tricc`, `tos`

## Context

A sample of `pc` or a trace gives an address. Until now only the names of functions could be found for it, by code inside `tos`. A debugger must say the source line, and [spec §10.11](../../spec/10-assembly-language.md#1011-open-questions) listed that as an open question.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**The assembler has a directive, `.loc`,** which says the line and the file of the instructions that follow. A compiler writes it. `tas -g` records the lines of the assembly file itself, up to the first `.loc`.

**An object has the lines** as `file` and `line` lines of its text. They are optional. An older reader rejects an object that has them, as it rejects any keyword that it does not know, and accepts all others.

**The linker writes a map,** a text file beside the program, with the address of each label and line. Images and executables stay as they are.

**`tricc -g` does not change the code.** The compiler keeps a line for each instruction of its intermediate form that computes a value, stores, calls or ends a block. An instruction that the optimizer moves keeps its line, and one that it makes has none and counts as part of the line before. A test compares the code with and without `-g`.

**Triune Objective-C needs nothing new.** `tobjc` already writes `#line`, so the lines of its programs are those of the `.to` files. `tos` puts all the C of one such line on one line before it compiles it, so that the numbers do not run on.

**`tos` always writes the maps** of the kernel, the libraries and the programs, in `maps/` beside the disk.

## Alternatives considered

### Lines inside the executable

The kernel would carry them on its small disk and never use them. A program on Triune OS that wants its own names has the labels of its classes already.

### DWARF

It is the format of other systems, and describes types, variables and the frames of calls. It is large and binary, made for registers and machines of all kinds. Lines and names are what is needed first, and a person can read the map.

### The places of local variables

A debugger could then show locals by their names. The allocator moves a variable between registers and the stack and leaves out what is not used, so each variable needs a list of places. The debugger shows registers, and global variables with their types from the source. Locals can be added as another kind of line in the map.

### Compile without the optimizer to debug

Then the program that is looked at is not the one that failed.

## Consequences

- Positive: a line for every address of the system, in C, TObjC and assembly.
- Positive: what was built and tested is what is debugged.
- Negative: optimized code steps back and forth between lines, and a line may have several stretches of code.
- Negative: the maps of the whole system take 2.2 MB beside the disk, and hold the paths of the files on the machine that built it.
