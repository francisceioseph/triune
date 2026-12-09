# ADR-0022: Build tricc as an SSA compiler driver with a hand-written runtime, variadic functions included

- **Status:** Accepted
- **Date:** 2026-12-09
- **Affects:** spec chapter 11, C compiler, toolchain, roadmap

## Context

[ADR-0018](0018-tricc-compiler.md) decided that `tricc`, the Tri-C compiler, is a Rust crate that reads Tri-C and writes TAS assembly. It starts from a subset of C: integer types, pointers, arrays, structures, functions, control flow and a basic preprocessor. It leaves the rest of C11 for later steps, variadic functions included. It does not say how the compiler is built inside, what the basic preprocessor accepts, how a C program starts and talks to TVM without a C library, or which headers a program can include. These questions must be settled before the M2 demo, a freestanding C program compiled and run on TVM ([roadmap](../architecture/roadmap.md#m2-binary-interoperability-and-c)), can be written.

The C ABI is already fixed: data model ([ADR-0015](0015-c-data-model.md)), calling convention ([ADR-0016](0016-c-calling-convention.md)), Tri-C operators ([ADR-0019](0019-tri-c-ternary-operators.md)), and objects and linking ([ADR-0017](0017-object-format.md), [ADR-0021](0021-text-objects-and-fixed-layout.md)). The minimal environment offers three services through `ECALL`: `exit`, `write` and `read` ([§9.4](../../spec/09-platform.md#94-environment-calls)).

## Decision

### Language accepted by the first version

- Everything ADR-0018 lists, and also `switch` and `goto`, `enum` and `typedef`, constant initializers for global arrays, structures and strings, and pointers to functions.
- **Variadic functions** and `<stdarg.h>`, moved forward from the later steps of ADR-0018. Arguments are passed as spec [§11.5](../../spec/11-c-abi.md#variadic-functions) describes. `va_list` and its operations are built-ins: `__builtin_va_list`, `__builtin_va_start`, `__builtin_va_arg`, `__builtin_va_end` and `__builtin_va_copy`. `<stdarg.h>` defines the standard names in terms of them.
- The ternary types `__trit`, `__tryte` and `__tword`, with the operators, literals and built-ins of ADR-0019.
- 64-bit arithmetic in full: `long`, `unsigned long`, `long long`, pointers in memory, `size_t` and the other LP64 types work as C requires. A 64-bit value lives in a register pair. Multiplication, division and remainder of 64-bit values call routines of the runtime.
- Left out of the first version: inline assembly, unions, bit-fields, and the rest of C11 that ADR-0018 leaves for later. Floating point waits for a floating-point extension.

### Preprocessor

- `#include "…"` and `#include <…>`; `#define` of object-like and function-like macros, without the `#` and `##` operators; `#undef`; `#if`, `#ifdef`, `#ifndef`, `#elif`, `#else` and `#endif`, with integer constant expressions and `defined`; `#error`.
- Left out: `#` and `##`, `__VA_ARGS__`, `#line`, `#pragma` and `_Pragma`.

### Compiler structure

- Stages: preprocessor, lexer, parser to an abstract syntax tree (AST), semantic analysis, an intermediate representation (IR), optimization, register allocation, and emission of TAS assembly.
- The IR is in **static single assignment (SSA)** form, built directly from the AST by the algorithm of Braun et al., "Simple and Efficient Construction of Static Single Assignment Form" (CC 2013): φ functions are created while the AST is translated, and trivial ones are removed.
- Optimizations in the first version: constant folding (binary and ternary operations), dead-code elimination (unused values and unreachable blocks) and copy propagation.
- After optimization the program leaves SSA form, with φ functions replaced by copies. Registers are then assigned by **linear scan**, with values that do not fit spilled to the stack.
- The IR is internal to the compiler, not part of the architecture. Its text format is documented in `tricc/README.md` and may change without an ADR.

### Driver and diagnostics

- `tricc` works like `cc`. `tricc a.c b.c -o prog` produces a program image. `-S` stops at assembly, `-c` stops at an object, `-E` stops after preprocessing. `tricc` uses the `tas` and `tld` crates as libraries, not as separate processes, and links the runtime automatically.
- `--emit=tokens`, `ast`, `ir`, `ir-opt` or `asm` prints that stage as readable text, for teaching and debugging.
- On the first error in a file, `tricc` prints `file:line:column: error: message` and exits with status 1. Warnings use the same form with `warning:`.

### Runtime and headers

- The runtime is written by hand in TAS, in `tricc/runtime/`:
  - `crt0.s` defines the entry point. It rounds `sp` down to a multiple of 24 ([§11.6](../../spec/11-c-abi.md#116-the-stack)), calls `main` and passes its result to `exit`.
  - `rt.s` holds the support routines the compiler calls, such as 64-bit multiplication and division and structure copies, and one C function per environment service: `void __exit(int status)`, which does not return, `int __write(int fd, const void *buf, int n)` and `int __read(int fd, void *buf, int n)`. Their arguments are already in `a0` … `a2` as the services expect them.
- The compiler knows nothing of environment calls. A program does input and output by calling the runtime.
- `tricc` provides these freestanding headers: `<stddef.h>`, `<stdint.h>`, `<stdbool.h>`, `<limits.h>`, `<stdarg.h>`, and `<triune.h>`, which declares the runtime functions, the limits of the ternary types and the prototypes of the `__builtin_t*` functions.

### Tests

- Each test is a C program with its expected output and exit status. It is compiled, assembled, linked and run on TVM. The generated assembly is not compared with a stored copy.
- The M2 demo is a C program in `tricc/examples/` that uses binary and ternary types and prints through the runtime.

## Alternatives considered

### Code generation straight from the AST, all variables on the stack

As in chibicc, each expression would be evaluated with a few temporary registers and every variable would live in memory. The compiler would be much smaller and its output easy to read. It would teach nothing about the middle of a compiler, and the code would load and store at every use. An SSA IR is the form most current compilers use, and it makes the optimizations above short to write.

### SSA by dominance frontiers

The classic construction, by Cytron et al., first computes dominators and dominance frontiers, then places φ functions and renames. It is the version in most textbooks, but it needs more passes and a non-SSA form of the IR first. Braun's algorithm reaches the same form in one walk of the AST.

### Graph-coloring or SSA-based register allocation

Graph coloring (Chaitin-Briggs), with copy coalescing, gives better code. Allocation on the SSA form exploits the chordal interference graph. Both are larger than linear scan, which is enough for a first version and can be replaced without changing anything outside the compiler.

### A built-in for environment calls

A `__builtin_ecall` would let C code call any service. It would put knowledge of the platform in the compiler and add to Tri-C a construct that will change when Triune OS replaces the minimal environment. Runtime functions keep that knowledge in one assembly file.

### Variadic functions later, as ADR-0018 planned

This keeps the first version smaller. But the ABI already supports variadic calls, and without them the demo cannot have even a minimal `printf`.

### Recovery from errors

Reporting many errors in one run, as GCC and Clang do, needs error recovery in the parser. Stopping at the first error is enough for the programs of the first version.

## Consequences

- The first `tricc` is larger than a direct AST-to-assembly compiler. In return, each classic stage of a compiler exists in the repository and can be shown with `--emit`.
- Variadic functions move into the first version. This changes the scope of ADR-0018, whose decision otherwise stands. Spec [§11.7](../../spec/11-c-abi.md#117-tri-c-extensions) gains the `va_list` built-ins.
- 64-bit operations and the runtime routines must be tested for every operator, signed and unsigned.
- The runtime functions depend on the minimal environment. When Triune OS arrives, `rt.s` changes and C programs do not.
- The roadmap gains the runtime, the headers and the demo as parts of the `tricc` item.
- Inline assembly, unions, bit-fields and error recovery remain future work.
