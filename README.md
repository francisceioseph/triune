# TRIUNE

**A balanced-ternary computer architecture, virtual machine and operating system: specified in the open, built from first principles.**

> **Status:** Draft 0.1, the specification is being written. Nothing here is stable yet; expect breaking changes until version 1.0.

---

## What is TRIUNE?

Almost every computer ever sold counts in base 2. TRIUNE counts in **balanced ternary**: every digit (a *trit*) takes one of three values: **−1, 0, +1**.

Balanced ternary is not a curiosity. It has properties binary lacks:

- **No sign bit.** Negative numbers are native. Negating a number means flipping each trit, with no two's complement and no asymmetric range.
- **Rounding is truncation.** Dropping low-order trits rounds to the *nearest* value, not toward zero or toward −∞.
- **Comparisons have three outcomes.** A single comparison yields *less / equal / greater*, which maps directly to a three-way branch.
- **Three-valued logic.** True / unknown / false (Kleene logic) is built into the hardware.

The Soviet *Setun* (1958) proved a balanced-ternary machine could be practical. TRIUNE asks what one would look like today, with virtual memory, a C compiler and a POSIX-style operating system.

The project has four parts, layered on top of one another:

| Layer | Name | What it is |
|-------|------|------------|
| Architecture | **TISA**, the TRIUNE Instruction Set Architecture | The normative specification: data types, registers, instructions, memory and privilege model. *This repository.* |
| Emulator | **TVM**, the TRIUNE Virtual Machine | A software implementation of TISA plus a set of virtual devices. |
| Toolchain | **TAS / tricc** | Assembler, linker, and the Tri-C compiler targeting TISA. |
| System | **Triune OS** | A Unix-like, POSIX-oriented operating system for TVM. |

## TISA at a glance

| Parameter | Value | Rationale |
|-----------|-------|-----------|
| Number system | Balanced ternary {T, 0, 1} | [ADR-0001](docs/adr/0001-balanced-ternary.md) |
| Tryte | 9 trits, range ±9 841 | [ADR-0002](docs/adr/0002-tryte-and-word-size.md) |
| Word | 27 trits = 3 trytes, range ±3 812 798 742 493 | [ADR-0002](docs/adr/0002-tryte-and-word-size.md) |
| Addressing | Tryte-addressable, 27-trit addresses | [spec/03](spec/03-memory-model.md) |
| Registers | 27 general-purpose (3-trit register field), `r0` hard-wired to zero | [spec/02](spec/02-programmer-model.md) |
| Instructions | Fixed length, one word (27 trits) | [spec/04](spec/04-instruction-encoding.md) |
| C / POSIX strategy | Binary-in-Ternary storage model | [ADR-0003](docs/adr/0003-posix-and-binary-interop.md) |

*(T is the conventional symbol for the trit value −1.)*

## Repository layout

```
triune/
├── spec/                  Normative specification of TISA (the "law")
├── docs/
│   ├── foundations/       Teaching material: balanced ternary, ternary logic, history
│   ├── architecture/      Non-normative system overview and roadmap
│   ├── adr/               Architecture Decision Records: why things are the way they are
│   └── glossary.md
├── tisa/                  Rust: the architecture as a library (encoding, semantics)
├── tvm/                   Rust: the TVM emulator and its command
├── tas/                   Rust: the TAS assembler and disassembler
├── tld/                   Rust: the TLD linker
├── tricc/                 Rust: the tricc compiler for Tri-C, with its runtime and headers
├── tref/                  Rust: a trit-by-trit reference model, the test oracle for TVM
├── conformance/           Self-checking assembly programs for every base instruction
├── firmware/              The firmware of the full platform, in TAS, and example kernels
├── os/                    Triune OS: kernel, C library, shell and utilities, in Tri-C
├── tobjc/                 Triune Objective-C: language, compiler to Tri-C and runtime
├── scripts/check.py       Checks numeric examples and links (run before committing)
├── AGENTS.md              Rules for AI agents working in this repository
├── CONTRIBUTING.md
├── CHANGELOG.md
├── LICENSE              Which license covers which files
└── LICENSE-*            CC BY 4.0 (documents); MIT and Apache-2.0 (code)
```

**Normative vs. informative:** text under `spec/` defines TISA; an implementation that contradicts it is wrong. Everything under `docs/` explains, motivates and teaches, but does not define. See [spec/README.md](spec/README.md) for the conventions.

## Where to start

New to ternary computing? Read in this order:

1. [Balanced ternary arithmetic](docs/foundations/01-balanced-ternary.md): counting, converting, adding and multiplying with three digits.
2. [Ternary logic](docs/foundations/02-ternary-logic.md): Kleene logic and tritwise operators.
3. [A short history of ternary computers](docs/foundations/03-history.md): Fowler, Setun, TERNAC.
4. [System overview](docs/architecture/overview.md): how TISA, TVM, the toolchain and Triune OS fit together.
5. The [specification](spec/README.md) itself.
6. [TAS](tas/README.md) and [TVM](tvm/README.md): assemble and run programs, such as `tas/examples/fib.s`.
7. [Triune OS](os/README.md): boot a Unix-like system to a shell prompt.

## Roadmap

See [docs/architecture/roadmap.md](docs/architecture/roadmap.md). In short:

1. **TISA 0.x:** settle the specification (data types → registers → encoding → privilege model).
2. **TVM:** an emulator for the unprivileged ISA, plus an assembler.
3. **Toolchain:** a C compiler backend.
4. **Privileged architecture:** traps, MMU, devices.
5. **Triune OS:** a monitor first, then a Unix-like kernel, then POSIX userland.

## Contributing

Ideas, corrections and design arguments are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md), especially the section on proposing changes to the specification, and run `python3 scripts/check.py` before opening a pull request. AI agents should also follow [AGENTS.md](AGENTS.md).

## License

The specification and documentation are licensed under [Creative Commons Attribution 4.0 International (CC BY 4.0)](LICENSE-CC-BY-4.0). Source code (TVM, TAS and the scripts) is licensed under either the [MIT license](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option. See [LICENSE](LICENSE) for which files fall under which license ([ADR-0011](docs/adr/0011-rust-monorepo-and-code-license.md)).
