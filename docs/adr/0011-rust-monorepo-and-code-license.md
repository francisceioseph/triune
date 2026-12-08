# ADR-0011: Implement TVM and TAS in Rust, in this repository, under MIT OR Apache-2.0

- **Status:** Accepted
- **Date:** 2026-12-08
- **Affects:** TVM, TAS, repository layout, licensing

## Context

Milestone M1 starts the first software: the TVM emulator and the TAS assembler. Three choices are needed before any code is written: the implementation language, where the code lives, and its license. The existing license, CC BY 4.0, is meant for documents and is not suitable for software.

## Decision

- **Language: Rust.** TVM and TAS are written in Rust.
- **Monorepo.** The code lives in this repository, beside the specification, as a Cargo workspace with one crate per tool (`tvm/`, `tas/`) and shared crates as needed.
- **Licenses.** Source code (the Rust crates, `scripts/`, and any build files) is dual-licensed **MIT OR Apache-2.0**, at the user's option. The specification and documentation stay under **CC BY 4.0**.

## Alternatives considered

### C

C is the language of the future Triune OS and C compiler, and many students read it. But 128-bit integers, which [ADR-0004](0004-emulator-value-representation.md) needs for products, are a compiler extension in C, and C has no standard build system or test runner.

### Go

Simple to read and quick to compile, but it has no native 128-bit integer, so every product would go through `math/big` or a hand-written multiplication.

### Separate repositories

One repository each for the specification, TVM and TAS would give each its own releases. While the specification is still a draft, most changes touch both the specification and the code, and separate repositories would turn each such change into several coordinated pull requests.

### MIT alone, or GPL-3.0

MIT alone has no patent grant. GPL-3.0 would require derived works to be open source, which limits reuse of an educational codebase in other projects.

## Consequences

- Rust's native `i64` and `i128` map directly onto ADR-0004's value representation, and `cargo test` runs unit and conformance tests.
- TVM can later be compiled to WebAssembly and run in a browser, for interactive teaching material.
- A specification change and its implementation can land in one commit, and conformance tests can sit next to the text they test.
- The repository has two licenses, so each file's license follows from its path. `LICENSE` explains the split.
- AGENTS.md must gain a *Build and test* section once the workspace exists.
