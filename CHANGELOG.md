# Changelog

All notable changes to the TRIUNE specification are recorded here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). The specification is versioned as described in [spec/README.md](spec/README.md#versioning).

## [Unreleased]

### Added

- Repository structure, contribution guide and license (CC BY 4.0).
- Foundations: balanced ternary arithmetic, ternary logic, history of ternary computing.
- Spec drafts: conventions, data types, programmer model, memory model, instruction encoding.
- ADR-0001 (balanced ternary), ADR-0002 (tryte and word size), ADR-0003 (POSIX and binary interoperability), ADR-0004 (emulator value representation).
- `scripts/check.py`: verifies numeric examples and Markdown links.
- `AGENTS.md` and `CLAUDE.md`: instructions for AI coding agents.
- Spec chapter 5 draft: base instruction set, opcode map, exceptions, pseudo-instructions and a worked example.
- ADR-0005 (opcode map and strict decoding), ADR-0006 (division rounding modes), ADR-0007 (signed shift amount).

### Changed

- Spec chapter 4: the instruction list moves to chapter 5; doubleword loads and stores (`LD`/`SD`) are dropped from the base set; the `DIV` rounding question is resolved by ADR-0006.
