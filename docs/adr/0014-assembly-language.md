# ADR-0014: Define a GNU-style assembly language with instruction-relative branch offsets

- **Status:** Accepted
- **Date:** 2026-12-08
- **Affects:** spec chapter 10, TAS, TVM (disassembly), teaching material

## Context

Milestone M1 needs an assembler, TAS, so that programs can be written as text instead of hand-encoded words. The specification already fixes the notation of numbers ([§1.4](../../spec/01-data-types.md#14-textual-notation)), the operand order of every instruction (chapters 5 and 6) and a list of pseudo-instructions, but not the language around them: comments, labels, directives, how a branch names its target, how a program places data, or what the assembler produces. Without a definition, every tool (TAS, the disassembler, the examples in the specification, a future compiler) would make its own choices.

## Decision

The assembly language is defined in [spec chapter 10](../../spec/10-assembly-language.md). Its main choices:

- **GNU `as` style.** One statement per line: optional `label:`, then an instruction or a directive. Directives start with a dot (`.word`, `.ascii`). Operands are separated by commas, in the order chapters 5 and 6 already use. Memory operands are written `imm(rs1)`.
- **Comments start with `;`**, as in the specification's existing assembly examples.
- **Case.** Mnemonics, register names and directives are case-insensitive; labels are case-sensitive.
- **Branch and jump targets.** A label is converted to an offset. A **number is an offset in instructions**, exactly as encoded, so `+1` falls through and `0` loops. This is what the disassembler prints, so disassembled code reassembles to the same words.
- **Out-of-range targets are errors.** TAS never rewrites a branch into a longer sequence; it reports the range and the distance. Each statement assembles to words that can be predicted from the source alone.
- **One location counter.** Assembly starts at `0h1000` (= 19683), the start of RAM in the minimal environment. `.org` moves the counter and `.align` pads to a multiple of 3. There are no sections until the object format of milestone M2.
- **Constants.** `LI rd, v` assembles to the shortest sequence: `ADDI` when *v* fits `imm15`, otherwise `LUI` + `ADDI`. It accepts numbers only, so its size is known before labels are resolved.
- **Addresses.** `LA rd, label` assembles to `AUIPC` + `ADDI`, relative to `pc`. The operators `%hi(x)` and `%lo(x)` split a value into the two immediates of `LUI` + `ADDI` ([§4.5](../../spec/04-instruction-encoding.md#45-building-constants)); in balanced ternary the split needs no correction term.
- **Data directives.** `.tryte`, `.word`, `.octet`, `.o16`, `.o32`, `.ascii`, `.asciz`, `.space`, `.align` and `.entry`.
- **Entry point.** `.entry` names it. Without `.entry`, the label `_start` is the entry point; without either, the program is rejected.
- **Output.** A `TRIUNE-IMAGE 1` file ([§9.5](../../spec/09-platform.md#95-program-images)).
- **File extension.** `.s`.

## Alternatives considered

### Intel / NASM style

Directives without a dot (`db`, `dw`, `section`) and different operand conventions. The specification already writes instructions in the RISC-V / MIPS tradition, and so do most courses that teach a load-store ISA.

### `#` comments

GNU `as` for RISC-V uses `#`, and so does the image format. But the specification's assembly examples already use `;`, and `;` cannot be confused with anything else in an operand.

### Branch targets as absolute addresses

GNU `as` reads a number in a branch as an address. Then the specification's `+1` would not work, and the disassembler would have to print addresses that change whenever code moves. Offsets in instructions are what the hardware encodes and what a reader of a trace sees.

### Branch relaxation

The assembler could replace an out-of-range `B3` by an inverted `B3` over a `JAL`. It is convenient, but it breaks the one-to-one link between source and output, and it needs an iterative layout pass. A short reach is a known trade-off of B3 ([§4.4](../../spec/04-instruction-encoding.md#44-the-three-way-branch)); making it visible is better for teaching.

### `.text` and `.data` sections

Separate sections are closer to real programs, but they need a rule for placing each section, which is the linker's job in milestone M2. A single location counter with `.org` covers M1.

### `LI` always two words

A fixed size is predictable but wastes an instruction for almost every constant. Because `LI` accepts only numbers, the shortest form is known in the first pass.

### Free arithmetic expressions

Allowing `label + 3` or `end − start` anywhere is powerful but needs an expression evaluator and rules for which expressions are relocatable. It can be added later without breaking programs written now.

## Consequences

- The examples of the specification can be written in assembly, and TAS can check them: the hello-world program of chapter 10 assembles to exactly the image of [§9.5](../../spec/09-platform.md#95-program-images).
- Disassembled code reassembles to the same words, which gives TAS a strong round-trip test.
- Programmers must split long conditional branches by hand.
- Named constants (`.equ`), expressions, macros and sections are not available yet; chapter 10 lists them as open questions.
