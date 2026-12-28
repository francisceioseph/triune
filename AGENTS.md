# AGENTS.md

Instructions for AI coding agents (and a quick orientation for humans) working in this repository. [CONTRIBUTING.md](CONTRIBUTING.md) is the full human guide; this file states the rules an agent must not miss.

## What this repository is

The specification and teaching material for **TRIUNE**, a balanced-ternary computer: the **TISA** instruction set architecture, the **TVM** emulator, a toolchain and **Triune OS**. It contains the specification and documentation, and the Rust workspace that implements them. It is meant to be published and used as educational material, so correctness and clarity matter more than speed.

## Layout and authority

| Path | Role | Authority |
|------|------|-----------|
| `spec/` | TISA specification | **Normative**: defines the architecture |
| `docs/adr/` | Architecture Decision Records | Record *why*; frozen once accepted |
| `docs/tutorial/`, `docs/foundations/`, `docs/architecture/`, `docs/glossary.md` | Teaching material, overview, roadmap | Informative |
| `scripts/check.py` | Consistency checker | Must pass before every commit |
| `tisa/`, `tvm/`, `tas/`, `tld/`, `tricc/`, `tref/`, `tdisplay/`, `tdb/` | Rust crates of a Cargo workspace ([ADR-0011](docs/adr/0011-rust-monorepo-and-code-license.md)): the architecture as a library, the emulator, the assembler, the linker, the C compiler, the reference model, a window for the screen, a debugger | Implement `spec/`; where they disagree, the code is wrong |
| `conformance/` | Self-checking assembly programs, one per group of instructions | Derived from `spec/`; every expected value is computed with code |
| `firmware/` | The firmware of the full platform, in TAS | Implements [spec §9.10](spec/09-platform.md#910-firmware) |
| `tobjc/` | Triune Objective-C: the language definition, the `tobjc` compiler to Tri-C and its runtime, `libtobjc` | [tobjc/language.md](tobjc/language.md) is normative for TObjC |
| `os/` | Triune OS: kernel and C library in Tri-C, shell, utilities and desktop in TObjC, and `tos`, the crate that builds them | [os/interface.md](os/interface.md) is normative for the OS; the kernel implements it |

If `docs/` and `spec/` disagree, `spec/` wins: fix `docs/`, or report the conflict.

## Hard rules

1. **No unrecorded design decisions.** Any change to the *meaning* of `spec/` (a field width, an encoding, a semantic, a new instruction) requires a new ADR in `docs/adr/` (copy `0000-template.md`, take the next number, add it to `docs/adr/README.md`) and an entry under *Unreleased* in `CHANGELOG.md`. Typos and clarifications that do not change meaning need neither.
2. **Never rewrite an accepted ADR's decision.** Write a new ADR that supersedes it and set the old one's status to `Superseded by ADR-NNNN`. Proposed ADRs may be edited.
3. **Do not invent design.** If a task needs a decision the spec and ADRs do not settle, stop and ask the user, or write it up as a *Proposed* ADR and say so. Never present an assumption as settled.
4. **Show and verify the arithmetic.** Every numeric example must state the decimal value next to the ternary literal, in a form `scripts/check.py` recognizes (see its docstring), for example `` `0t1T0` (= 6) `` or `` 25 = `0t10T1` ``. Compute values with code, not by hand.
5. **Run the checker** and make sure it passes before finishing:

   ```bash
   python3 scripts/check.py
   ```

6. **Do not fabricate sources.** Historical claims and citations in `docs/foundations/03-history.md` must be ones you can stand behind. If unsure, mark the claim for verification instead of guessing.

7. **Write programs in TObjC.** Only what is critical is in C: what runs below TObjC, what the system needs to start, and what runs as `root` for others. Speed and convenience are not reasons. [ADR-0101](docs/adr/0101-tobjc-unless-critical.md) has the closed list; do not add to it without the user's yes. If TObjC cannot do something well, mend TObjC or say so.

## Notation (from spec/01-data-types.md)

- Trits are `T` (−1), `0`, `1`. Literals: `0t` prefix, most-significant trit first: `0t1T0` = 6.
- Heptavintimal (base 27, 3 trits per digit), prefix `0h`. Digits 1–9, A–D = 1…13; Z Y X W V U S R Q P N M L = −1…−13 (no `T`, no `O`).
- Trits are numbered `t0` (least significant) upward; a field `t12–t26` includes both ends.
- Tryte = 9 trits; word = 27 trits; doubleword = 54 trits.
- Use the Unicode minus `−` for negative numbers in prose and tables; the checker understands it.

## Writing style

- English, US spelling. Short sentences; tables over prose for parameters.
- MUST / SHOULD / MAY in capitals only in `spec/`, per BCP 14 (see `spec/README.md`).
- In `spec/`, separate requirements from explanations: put explanations in `> **Note.**` or `> **Rationale.**` blocks.
- Link between documents with relative links; anchors follow GitHub's heading slugs (the checker verifies them).
- Every new chapter or document gets a status line (`**Status:** Draft`) and must be linked from the relevant index (`spec/README.md`, `docs/README.md`, `docs/adr/README.md`).

## Commits

- Imperative mood with a scope prefix: `spec(encoding): …`, `docs(foundations): …`, `adr: …`, `chore: …`.
- Commit only when the user asks. Never push without being asked.

## Build and test

TVM and the assembler are written in Rust, in a Cargo workspace in this repository ([ADR-0011](docs/adr/0011-rust-monorepo-and-code-license.md)). Code is licensed MIT OR Apache-2.0; documents stay CC BY 4.0. The design of the crates is described in [tvm/README.md](tvm/README.md#design).

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 scripts/check.py
```

All four must pass before every commit; CI runs the same commands.

- Architecture belongs in `tisa/` (values, encoding, pure semantics); state and I/O belong in `tvm/`.
- `tref/` must stay independent of `tisa::semantics` and of host integer arithmetic: it is the oracle that checks them. A change to the semantics of an instruction changes `tisa`, `tref` and the conformance suite together.
- Cite the spec section a module or function implements. When a spec table or worked example changes, update the test that checks it.
- No new dependencies without asking the user: the crates use only the standard library on purpose.
