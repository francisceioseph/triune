# ADR-0018: Write the Tri-C compiler, tricc, in Rust, starting from a subset of C

- **Status:** Accepted
- **Date:** 2026-12-09
- **Affects:** C compiler, toolchain, Cargo workspace, roadmap

## Context

Milestone M2 ends with a freestanding C program compiled and run on TVM ([roadmap](../architecture/roadmap.md#m2-binary-interoperability-and-c)). TRIUNE's C dialect, **Tri-C**, is standard C under the BiT model with the ternary types as extensions ([ADR-0003](0003-posix-and-binary-interop.md), [ADR-0015](0015-c-data-model.md)). A compiler for it can be written from scratch, ported from an existing small compiler, or built as a backend of a large one. The workspace uses only the Rust standard library, and the project is teaching material.

## Decision

- The compiler is **`tricc`**, a new crate in the Cargo workspace ([ADR-0011](0011-rust-monorepo-and-code-license.md)), written in Rust with only the standard library.
- It reads Tri-C and writes TAS assembly ([chapter 10](../../spec/10-assembly-language.md)). The assembler and linker do the rest ([ADR-0017](0017-object-format.md)).
- It starts from a **subset** of C, enough for the M2 demo: integer types, pointers, arrays, structures, functions, control flow, and a basic preprocessor. Unions, bit-fields, variadic functions and the rest of C11 follow in later steps.
- Floating point is left out until TRIUNE has a floating-point extension.
- It generates code that requires extension "B".

## Alternatives considered

### Port an existing small compiler

Compilers such as chibicc or LCC, or a backend for QBE, would reach full C sooner. They are written in C, so the repository would gain a second implementation language, third-party code with its own license and history, and a build step outside Cargo.

### An LLVM backend

LLVM would bring all of C and industrial optimizations. But a backend is a very large project, it lives outside this workspace, and its machinery would hide the code generation the project wants to teach.

## Consequences

- Each stage of compilation is written in this repository and can be read alongside the specification.
- `tricc` compiles only a subset of C at first. The C programs that can run on TRIUNE grow with it.
- Every Tri-C program needs extension "B". The base set alone cannot run compiled C.
- The C ABI (spec chapter 11) and the object format must be specified before `tricc` can link with other code.
