# ADR-0122: TISA Explorer and Logic Lab

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** [os/README.md](../../os/README.md) (`/apps`), [os/tui.md](../../os/tui.md) (`TOTextDocument`, wires); the modules `TISA`, `Explorer` and `Circuit`; adds a library to those of [ADR-0083](0083-shared-libraries.md)

## Context

The roadmap has two programs that show the machine from inside: one for the instructions, and one for the gates below them. The first needs to know the instruction set, which until now only the Rust tools do. An assembler on Triune OS will need the same knowledge.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**One module knows the instructions.** `TISA`, in TObjC, has a table of the operations, reads and writes the text of an instruction, says what is wrong with a word, and names its fields. A small machine in it runs the base set and extension B. It has no system registers, no paging and no real numbers: an instruction of those stops it, and it says why.

**The module is checked against the Rust crates.** A test gives 3000 words to both: one in eight is random, and the others are operations with random operands. The text, what a word is that is no instruction, and the registers after each instruction must be those of `tisa` and `tvm`. `spec/` stays the authority for both.

**TISA Explorer is a list of instructions.** The chosen one shows as text and as trits, field by field. Changing either changes the other. A word that is no instruction is kept as `.word N`, with the reason. Step and Run use the small machine, never the real processor, so nothing the user writes can harm the program. A click on Run runs at most 2000 instructions, so the window always answers. Its files end in `.tisa` and hold a line for each instruction.

**Logic Lab joins gates of two inputs.** The inputs are `x`, `y` and `z`; the constants −1, 0 and 1 are there too. A gate is `MIN`, `MAX`, `TIMES`, `SUM`, `CONS`, `NEG` or a table of the user's own. The first five are the operations of the machine with the same meaning, and a test compares them. A circuit has at most 26 gates and no circles: it has a value for each input, and no memory.

**A file of Logic Lab is a text,** ending in `.gates`, with a line for each gate: `SUM g1 z`. A table of its own is a number of 9 trits, −9841 to 9841, whose trit `t(3a + b + 4)` is the value for `a` and `b`: `TABLE 9841 x y` is always 1.

**A document that is a text** has a class, `TOTextDocument`: its subclass says its text and takes one, and files, drafts and Undo follow from that.

**A library of their own.** The three modules are in `/lib/libtisa`, at `0h3650000`. A program that uses a library promises memory for all of it, whatever it touches ([ADR-0080](0080-pages-when-touched.md)). In `libkit` these modules cost 87 pages more in every session, for the shell uses the kit too, and a desktop that just fitted in 3¹⁴ (= 4782969) trytes no longer did. Now only the programs that import them pay. An executable names at most four libraries, so this is the last one that a program can add to the others.

## Alternatives considered

### Run the instructions on the processor

It would be exact by itself. It needs memory that is written and then executed, and a way to stop after each instruction, for little gain in a program that teaches.

### Generate the table from `tisa`

One source instead of two. But then the program could not be read without the generator, and the test already finds any difference.

### Circuits with memory

A circle of gates needs an order of events and a clock. It is a good later step; the first circuits to learn have none.

## Consequences

- Positive: the assembler for Triune OS can use the module `TISA`.
- Positive: a new instruction in the specification makes the test fail until the module has it.
- Negative: the instruction set is now written in one more place.
- Negative: a program in TISA Explorer has no labels: a branch says how many trytes away it goes.
- Negative: more than 6 gates in one column cover each other in a window of the first size.
