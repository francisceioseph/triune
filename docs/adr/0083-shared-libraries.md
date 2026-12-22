# ADR-0083: Share libraries at fixed addresses

- **Status:** Accepted
- **Date:** 2026-12-21
- **Affects:** [spec §12.6](../../spec/12-objects-and-linking.md#126-executables), `tisa`, `tld`, `tobjc` and its runtime, `tos`, and the kernel, C library and disk of Triune OS; changes the format of [ADR-0027](0027-executable-format.md) and what [ADR-0040](0040-sections-collection-and-method-pruning.md) leaves out

## Context

Each program carries its own copy of what it uses of the C library, the runtime and the kit. The 47 programs of `/bin` take 4 567 930 octets, of which `workspace` is 856 386, over half of the largest file there can be. Two programs that run at once hold two copies in memory.

Since [ADR-0080](0080-pages-when-touched.md) processes share the pages of a file they run. A library in a file of its own would be shared by all of them.

The usual way, position-independent code and a dynamic linker, costs a table of addresses in each process, an indirect call for each function of a library, and a program that runs before every other.

## Decision

**Fixed addresses.** A library is linked once, at addresses that are its own. A program is linked with those addresses, and the kernel maps both. There is no dynamic linker, no table and no indirect call.

| | Base | Holds |
|--|------|-------|
| program | `0h3000000` (= 1162261467) | |
| `libc` | `0h3400000` (= 1219657095) | the C library and the routines of `tricc` |
| `libtobjc` | `0h3500000` (= 1234006002) | the runtime, the Foundation and `System` |
| `libkit` | `0h3600000` (= 1248354909) | every other module of `os/user/lib/to` |

**A stamp instead of a version.** A program is right only for the very library it was linked with. Its header holds a number made from the contents of each library. If the one in `/lib` has another, `execve` fails with `ENOEXEC` and the console says which. A library that changes needs its programs linked again: `tos` builds them all together.

**The format, version 2.** Three segments, so that constants can no longer be executed, and a list of up to four libraries. Version 1 is no longer read.

**Data is private.** Each process has its own copy of a library's data, made page by page when it is written.

**A library names nothing of a program.** Two things did. `__start` called `main`: `crt0.s`, which stays in the program, now passes it. The runtime read the list `TO_extensions`: `start.s`, the start of a TObjC program, now gives it to `to_attach` before `main`. The list holds the extensions of the libraries too. A selector is one string at one address: a library defines those it uses, and what is linked after it uses the same.

**What is left out.** A library holds every function and every method. A program still leaves out what it does not reach, as ADR-0040 says, but now counts the selectors that the libraries send.

**Programs without libraries.** `init`, `true` and `false`. The first must run whatever is in `/lib`.

## Alternatives considered

### Position-independent code and a dynamic linker

A library could then change without its programs. That matters where programs come from many places. Here one build makes them all, and each call would pay for it.

### A table of jumps at a fixed place in each library

Programs would call through the table, so that functions could move. The data, the classes and the offsets of their fields would still have to stay, and most changes to the kit change those.

### A version number

Someone must remember to change it. If they forget, the program jumps into the middle of a function.

### One library

The kit is 780 378 octets, and the C library 48 902. A small program would map all of it and promise memory for its data.

### An error of its own, as Linux's `ELIBBAD`

POSIX has none. `ENOEXEC` says that the file cannot run here. But `execvp` gives such a file to `sh`, so it now looks first whether the file starts as text does.

## Consequences

- `/bin` and `/lib` take 1 374 672 octets: 476 670 and 898 002. `echo` goes from 34 980 to 1642, and `workspace` from 856 386 to 26 212.
- Copying the largest program takes 74 % fewer instructions, and `ls /bin | wc -l` 22 % fewer. The first boot takes 7 % more: what the shell uses is spread over more pages of the kit.
- A process that uses the kit promises memory for all of its data, some 30 pages, though it touches few.
- A disk of an earlier build holds programs of version 1, which no longer run. Its file system gets another magic, the trytes 84, 70, 51 (`TF3`, 19 759 822 833), so that the kernel refuses it at once; `tos run` builds a new one and keeps the old as `disk.old1.img`. Programs that a person compiled must be linked again when a library changes.
- Code in constants can no longer run; `mmap` and `mprotect` give a page that can ([ADR-0082](0082-mapped-memory-and-spawn.md)).
- `/lib` must hold only what the build put there. A program cannot write to a library that is in use: `ETXTBSY`.
