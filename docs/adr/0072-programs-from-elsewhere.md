# ADR-0072: Keep programs written for other systems in `os/ports/`, as they came

- **Status:** Accepted
- **Date:** 2026-12-19
- **Affects:** the new directory [os/ports/](../../os/ports/README.md), the system disk, `LICENSE`

## Context

Milestone M21 runs C programs that were not written for Triune OS. Their code belongs to others, under other licenses, and it must be clear what is theirs and what was changed. The tests must build them without a network, as everything else here.

Most known programs need floating point, which Tri-C does not have ([spec §11.1](../../spec/11-c-abi.md#111-data-types)): the usual `awk`, Lua and `bc`. Two small ones do not: zForth, a Forth of about 1000 lines under the MIT license, and kilo, an editor for the terminal of about 1300, under the BSD license of two clauses.

## Decision

- Each program has a directory, `os/ports/NAME/`, which holds its C files as they came, its license, and `PORT.md`.
- `PORT.md` names where the files come from, the commit, the SHA-256 of each file as it came, and each change with its reason. A change is made only where the program cannot work without it. What can be added to the C library or the compiler instead goes there.
- `tos` compiles every C file of the directory and links them into `/bin/NAME`. Files under `os/ports/NAME/root/` go to the same paths of the system disk.
- [LICENSE](../../LICENSE) lists these programs and their licenses.
- The same files are built on Linux with the same input, and what they wrote there is kept as what the tests expect.

zForth comes first, then kilo.

## Alternatives considered

### Fetch the sources when building

The repository would hold nothing of others. But the build and CI would need a network, and break when a repository moves.

### A patch for each program

The files would be exactly as they came, with the changes in a file applied by the build. With one or two changed lines, a list in `PORT.md` is easier to read.

### A `cc` on Triune OS, to build them there

`tricc` is written in Rust and runs on the host. A compiler that runs on Triune OS is another project.

## Consequences

- The repository holds about 80 KB of code under other licenses.
- What these programs need shows what Triune OS lacks: see [ADR-0073](0073-c-for-ported-programs.md).
- They are small. `zforth` has 20 369 trytes of code and `kilo` 24 681, next to 139 344 of `edit`. zForth takes 8 897 263 instructions to start, most of them to read its core, and a key in kilo takes 353 000.
- They do not get updates by themselves. `PORT.md` says what to compare with.
