# ADR-0040: Give each function its own section, let the linker drop unreachable sections, and leave out methods no selector reaches

- **Status:** Accepted; since [ADR-0083](0083-shared-libraries.md) a shared library holds every method, and this applies to the programs
- **Date:** 2026-12-10
- **Affects:** spec chapters [10](../../spec/10-assembly-language.md) and [12](../../spec/12-objects-and-linking.md), `tas`, `tld`, `tricc`, `tobjc`, `os/` (`tos`)

## Context

`tld` links every object it is given whole. An object has at most four sections ([spec §12.1](../../spec/12-objects-and-linking.md#121-contents-of-an-object)), so the smallest unit the linker can leave out is a source file, and the build of Triune OS gives it whole libraries. A program that writes one line still carries all of `stdio.c`, the runtime of [ADR-0031](0031-tobjc-runtime-abi.md) and the whole Foundation.

After M8, `sh` is 136 596 octets; it was 33 876 in Tri-C. An empty TObjC program is 68 084 octets. The programs of `/bin` add up to about 1.5 MB, and loading them is a large part of the time the boot tests take. Measured in trytes, `sh` holds:

| Part | Trytes |
|------|-------:|
| The C library (`stdio.c` alone: 4 788 of `.text`, 3 172 of `.bss`) | about 15 500 |
| `libtobjc` in C and assembly | about 8 200 |
| The Foundation module | 14 049 |
| The `System` module | 17 815 |
| `sh` itself | 14 736 |

Collecting unused code at link time is not enough for TObjC. A method is reached from its class's method table, and the class from every message sent to it. Its address is in the table even when nothing calls it. But the runtime compares selectors by address ([ADR-0031](0031-tobjc-runtime-abi.md)), and there is no way to make a selector from a string. A method whose selector the program never names can never be found by `to_msgSend`.

[Spec §12.7](../../spec/12-objects-and-linking.md#127-open-questions) lists archives "from which the linker takes only what is used" as an open question.

## Decision

### 1. Sections with names

An object's section is named by a **kind**, one of `.text`, `.rodata`, `.data` and `.bss`, optionally followed by `.` and a **suffix** spelled like a label: `.text.main`, `.rodata.L3`. An object may hold any number of sections of each kind, each named once. The kind decides everything the old name decided: whether the section holds contents, and which output section it goes to.

- **Assembly.** The directive `.section` *name* continues in the named section. `.text` and the other three stay, meaning `.section .text` and so on. Each section has its own location counter.
- **Layout.** Within an output section, the sections of that kind follow object by object and, within an object, in file order. An object with only the four plain sections is laid out as before.
- **References.** A reference from one section to a label of another section of the same file is already a relocation ([spec §12.3](../../spec/12-objects-and-linking.md#123-relocations)). Nothing new is needed.

### 2. Removing unreachable sections

A linker MAY, when asked, remove every section that is not **reachable**:

- the section that holds the entry point is reachable;
- a section is reachable if a reachable section has a relocation whose target is in it: a symbol it defines, or the section itself by name.

An absolute target reaches nothing. `tld` does this with `--gc-sections`, and the library with an option of `link_exec`. Undefined and duplicate symbols are checked in every object before collection, so a program's errors do not depend on whether it is collected.

### 3. One section per function

`tricc` puts each function in `.text.`*name* and each item of data in `.rodata.`*label*, `.data.`*label* or `.bss.`*label*. Without collection, the layout keeps the order it had, so the kernel, which is linked without collection, keeps its layout up to alignment.

`tos` links the programs of `/bin` and the test programs with collection. It links the kernel without collection. The kernel is small next to the programs, and collecting it is left for when it needs it. The firmware is written in TAS and linked as before.

### 4. Methods no selector reaches

A program holds a method only if the program **names** its selector. A selector is named by:

- a message sent;
- a selector used as a value, for example passed to `respondsTo:`;
- the selectors `libtobjc` sends itself (`RUNTIME_SELECTORS`);
- the selectors that the C of `libtobjc` names (`foundation.c` and `runtime.c`).

The method's own row in its class's table does not name it.

`tobjc` compiles a module with a set of selectors to **keep**. It leaves out the body and the table row of every method whose selector is not in the set. It also reports the selectors the module names outside its tables. `tos` builds a program by a fixed point:

1. Start with S = the selectors of `libtobjc`.
2. Compile the program and every module it imports, the Foundation included, keeping S.
3. Add to S every selector those modules name. If S grew, go back to step 2.

S only grows, and it is bounded by the selectors of the program, so the loop ends. Functions have no mentions of their own: what any function names counts, even a function that collection later drops. This keeps a few methods more than needed, and is safe. The C is compiled once, from the last pass. The root class `TOObject` is written in C (`foundation.c`) and stays whole. The rows of an extension follow the same rule, and the program module lists only the rows kept. A module's interface (`.toi`) does not change.

## Alternatives considered

### Archives of whole objects

The linker would take an object from a library only if it defines a symbol that is still undefined, as `ar` archives do. This needs no change to the object format. But it removes nothing from the files that matter: every program uses `stdio.c`, `runtime.c` and the Foundation. It would also need the libraries split into many small files.

### Collecting by symbol inside a section

The linker would cut `.text` at each symbol. But a branch inside a section is resolved by the assembler and leaves no relocation, so the linker cannot move or remove code between two symbols safely.

### Pruning methods in the linker

The linker would remove a method's table row when nothing names its selector. A table is an array in one section, so removing a row would mean rewriting the counts and offsets of `libtobjc`'s structures. The linker would have to know the runtime's ABI. Pruning in `tobjc`, which writes the tables, keeps the linker generic.

## Consequences

- Programs carry only the functions, data and methods they can reach. The sizes measured after each step are recorded below.
- `tricc`'s objects have many more sections, and calls between functions of one file become relocations. These relocations have the same form and the same size as calls between files.
- `tos` compiles the Foundation and each imported module once per program, instead of once per build. This costs about 0.1 s per module and per program.
- A future way to make a selector at run time, such as from a string, would break the rule of §4. It would need every method kept, or a list of the selectors that may be made.
- Collection stays optional in `tld`, as in other linkers: an object linked by hand keeps everything unless `--gc-sections` is given, and `tos` asks for it.
- The kernel stays as it is. If code is ever reached only through an address the linker does not see, collecting it would need a way to name extra roots.

## Measurements

Sizes in octets of the executables `tos` builds, and the instructions TVM runs for the session `ls /bin | wc -l` of the `profile` test:

| | Before | Collection (§1–3) | And pruning (§4) |
|---|---:|---:|---:|
| `true` | 25 752 | 1 580 | 1 580 |
| An empty TObjC program | 70 366 | 1 580 | 1 580 |
| `pwd` | 108 294 | 68 502 | 39 132 |
| `cat` | 111 190 | 82 638 | 53 026 |
| `sh` | 136 836 | 115 144 | 97 852 |
| The 20 programs of `/bin` | 1 772 754 | 1 255 728 | 837 632 |
| Instructions of `ls /bin \| wc -l` | 10.8 million | 9.67 million | 8.87 million |

The boot tests went from 29.3 s to 23.8 s on the same machine, although `tos` now compiles the Foundation and `System` once per program.
