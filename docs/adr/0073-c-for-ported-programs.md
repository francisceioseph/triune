# ADR-0073: Add to Tri-C and its library what ported programs need

- **Status:** Accepted
- **Date:** 2026-12-19
- **Affects:** `tricc`, the C library of Triune OS, [os/posix.md](../../os/posix.md)

## Context

With the preprocessor of another compiler in the place of its own, `tricc` compiles zForth and kilo ([ADR-0072](0072-programs-from-elsewhere.md)) whole. So the language of Tri-C is enough, and what is missing is in the preprocessor, which [ADR-0022](0022-tricc-design.md) left without `#`, `##` and variadic macros, and in the C library.

## Decision

### 1. The preprocessor and the compiler

- `#`, `##`, `...` and `__VA_ARGS__` work as C11 §6.10.3 says. A call of a macro with `...` may leave the last comma out, as C23 allows.
- `__attribute__((…))` is accepted anywhere and has no effect, if it only advises a compiler or asks for warnings: `unused`, `noreturn`, `format` and the like. One that changes what a declaration means, such as `packed`, is an error, since to ignore it would be wrong.
- A local variable declared `volatile` lives in memory. Until now `tricc` took no notice of `volatile`, and kept such a variable in a register, which `longjmp` brings back to an old value. C11 §7.13.2.1 says that it must keep its last one.

### 2. The C library

| Header | Added |
|--------|-------|
| `<setjmp.h>` | `setjmp`, `longjmp` |
| `<stdio.h>` | `sscanf`, `vsscanf`: the conversions `d i u x X o c s [ n %`, with `*`, a width, and the lengths `hh h l ll z` |
| `<stdio.h>` | the precision in `printf` (`%.20s`, `%.*s`, `%.3d`) and `*` as a width; `getline` |
| `<stdlib.h>` | `strtol`, `strtoul`, `atexit` for 32 functions |
| `<string.h>` | `strstr` |
| `<sys/time.h>` | `struct timeval`, `gettimeofday` |
| `<getopt.h>`, `<unistd.h>` | `getopt`, as POSIX defines it: options end at the first argument that is none |

`jmp_buf` is 12 words: `ra`, `sp` and `s0` to `s9`, which is what a function must leave as it found it ([spec §11.4](../../spec/11-c-abi.md#114-registers)).

### 3. Checked against another system

The programs of `os/tests/posix/` that test these functions are compiled on Linux too, and what they write there is what the tests expect.

## Alternatives considered

### Change the programs instead

A few lines of each would avoid `##` or `sscanf`. The next program would need the same again, and the purpose of the milestone is that programs run as they are.

### Treat a function that calls `setjmp` in a special way

Compilers keep every variable of such a function in memory, so that more programs work than C11 promises. Programs that follow C11 do not need it.

### Add the rest of `<stdlib.h>` and `<string.h>` now

`qsort`, `bsearch`, `strtok` and others are easy to write. Without a program that needs them there is nothing real to test them with.

## Consequences

- Programs with the usual macros compile. The examples of C11 §6.10.3.5 are tests of `tricc`.
- `setjmp` saves no signals: there is no `sigsetjmp`.
- Scanning has no floating point, as the rest of Tri-C.
