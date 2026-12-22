# TISA: The TRIUNE Instruction Set Architecture

**Version:** 0.1-draft
**Status:** Draft. Every chapter may change incompatibly.

This directory is the **normative** definition of TISA. An implementation (such as TVM) conforms if it behaves as described here; where an implementation and this text disagree, the implementation is wrong, or this text has a bug that must be fixed here first.

## Chapters

| # | Chapter | Status |
|--:|---------|--------|
| 1 | [Data types and notation](01-data-types.md) | Draft |
| 2 | [Programmer model](02-programmer-model.md) | Draft |
| 3 | [Memory model](03-memory-model.md) | Draft |
| 4 | [Instruction encoding](04-instruction-encoding.md) | Draft |
| 5 | [Base instruction set](05-base-instructions.md) | Draft |
| 6 | [Binary interoperability extension ("B")](06-binary-extension.md) | Draft |
| 7 | [Privileged architecture: modes, traps, interrupts](07-privileged.md) | Draft |
| 8 | [Virtual memory and atomic access](08-virtual-memory.md) | Draft |
| 9 | [Platform: TVM devices, boot protocol](09-platform.md) | Draft |
| 10 | [Assembly language](10-assembly-language.md) | Draft |
| 11 | [C application binary interface](11-c-abi.md) | Draft |
| 12 | [Objects and linking](12-objects-and-linking.md) | Draft |
| 13 | [Real numbers in balanced ternary ("F")](13-ternary-reals.md) | Draft |

## Conventions

### Requirement keywords

The key words **MUST**, **MUST NOT**, **REQUIRED**, **SHALL**, **SHALL NOT**, **SHOULD**, **SHOULD NOT**, **RECOMMENDED**, **MAY** and **OPTIONAL** are to be interpreted as described in [BCP 14](https://www.rfc-editor.org/info/bcp14) (RFC 2119, RFC 8174) when, and only when, they appear in all capitals.

### Informative material

Text in blocks marked **Note** or **Rationale**, examples, and anything under `docs/` is informative: it explains but does not add requirements.

> **Rationale.** Keeping explanations visually separate from requirements lets a reader find "what must happen" quickly, and lets a teacher find "why" just as quickly.

### Trit numbering

Trits within any value are numbered from **t0, the least significant trit (LST)**, upward. In a 27-trit word, t26 is the most significant trit (MST). A field written `t12–t26` includes both ends.

### Literals

Numbers in this specification are decimal unless prefixed. Balanced-ternary literals use the prefix `0t` and are written most-significant trit first (`0t1T0` = 6). Heptavintimal literals use the prefix `0h`. See [chapter 1](01-data-types.md#14-textual-notation).

### Pseudocode

Instruction semantics are given in a small pseudocode where `x[r]` is register *r*, `M[a]` is the tryte at address *a*, `←` is assignment, and all arithmetic is exact integer arithmetic unless a `wrap27(·)` or similar function is applied explicitly.

## Versioning

TISA is versioned `MAJOR.MINOR`:

- While `MAJOR` is 0, any change may be incompatible.
- From 1.0 on, `MINOR` releases only add (new optional extensions, clarifications); anything that changes the meaning of existing valid programs requires a new `MAJOR`.

Every change to this directory needs an [ADR](../docs/adr/) and a [CHANGELOG](../CHANGELOG.md) entry; see [CONTRIBUTING](../CONTRIBUTING.md).
