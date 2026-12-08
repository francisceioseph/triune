# ADR-0005: Use a symmetric opcode map and strict decoding

- **Status:** Accepted
- **Date:** 2026-12-08
- **Affects:** spec chapters 4 and 5, TVM decoder, assembler

## Context

Chapter 4 fixes a 6-trit opcode field (729 values) and an R-format `fn` field of 12 trits. Chapter 5 must assign opcodes to the base instructions and decide what happens to fields an instruction does not use.

## Decision

1. **One opcode per instruction.** Every base instruction has its own opcode; `fn` is not used to multiplex unrelated operations. The only `fn` use in the base set is the rounding mode of `DIV`/`REM` ([ADR-0006](0006-division-rounding-modes.md)).
2. **Class + operation digits.** The opcode is read as two heptavintimal digits: class (t3–t5) and operation (t0–t2).
3. **Negation symmetry.** The immediate form of a register–register instruction has the negated class digit (`ADD` = `0h11`, `ADDI` = `0hZ1`), and a store has the negated class of its load (`LW` = `0h33`, `SW` = `0hX3`).
4. **Strict decoding.** An unassigned opcode, or a non-zero value in a field the instruction does not use, raises *illegal-instruction*.

## Alternatives considered

### RISC-V-style shared opcodes with function codes

Group all R-format arithmetic under one opcode and select the operation with `fn`. Saves opcode space, but TISA has 729 opcodes and its base set needs 32; the extra decode level would make the encoding harder to learn and to hand-decode.

### Dense sequential numbering

Assign opcodes 1, 2, 3 … in list order. Simple, but it gives a reader no structure to remember, and it does not survive extensions gracefully.

### Ignore unused fields

Common in older ISAs. It makes software that sets those fields "work" by accident, which prevents those fields from ever being given a meaning.

## Consequences

- A disassembler or a student can tell the group of an instruction from its first digit, and register/immediate pairs from the sign of that digit.
- 32 of 729 opcodes are used by the base set. Classes `8` and `A`–`D`, most negative classes, and most operation digits within the used classes remain free for extensions. Extension "B" uses classes `6`/`U` and `7`/`S` ([spec chapter 6](../../spec/06-binary-extension.md#64-opcode-map)).
- TVM must check reserved fields on every decode. With a decoded-instruction cache ([ADR-0004](0004-emulator-value-representation.md)) the cost is paid once per instruction word.
