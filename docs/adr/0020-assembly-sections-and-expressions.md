# ADR-0020: Add sections, expressions, constants, macros and inclusion to the assembly language

- **Status:** Accepted
- **Date:** 2026-12-09
- **Affects:** spec chapter 10, assembler, C compiler

## Context

The assembly language of [ADR-0014](0014-assembly-language.md) assembles one file into a complete program image. It has one location counter, values that are a number or a single label, and no way to name a constant. Milestone M2 needs more: the compiler `tricc` writes assembly that is assembled into relocatable objects and linked ([ADR-0017](0017-object-format.md), [ADR-0018](0018-tricc-compiler.md)), and C data needs sections and alignments up to 24 ([ADR-0015](0015-c-data-model.md)). Spec §10.10 lists these additions, and the user chose to add all of them in M2: sections and relocations, character literals, named constants and expressions, macros and file inclusion.

## Decision

Following ADR-0014, the additions use the syntax of the GNU assembler where it fits:

- **Sections.** `.text`, `.rodata`, `.data` and `.bss` select the current section. Each has its own location counter, an offset from the start of the section. A file starts in `.text`. `.bss` holds only space.
- **Symbols.** Labels are local to their file. `.global` (or `.globl`) makes one visible to other objects. A label used but not defined is an external symbol when assembling an object.
- **Expressions.** A value is an expression of numbers, labels, constants and character literals, with unary `+` and `-`, binary `+`, `-`, `*`, `/`, `%` and parentheses. An expression is either **absolute** (a number) or **relocatable** (a symbol plus a number). The difference of two labels in the same section is absolute.
- **Targets.** An absolute target is an offset in instructions, as before; a relocatable one is an address.
- **Constants.** `.equ name, value` defines an absolute symbol. Its value must be known where it is defined.
- **Character literals.** `'a'` and the escapes of strings denote one octet.
- **Alignment.** `.align n` pads to a multiple of *n*, a divisor of 24; `.align` alone still means 3. `.org` sets the offset in the current section and cannot move it backwards.
- **Data.** `.o64` emits 8 octets, for `long` values and pointers.
- **Macros.** `.macro name params` … `.endm` defines a macro. In its body, `\param` is replaced by the argument's text and `\@` by a number unique to each expansion.
- **Inclusion.** `.include "file"` inserts a file, found relative to the including file.

A file assembled to an image is assembled to an object and linked alone, so a program with no section directives is laid out exactly as before.

## Alternatives considered

### A smaller set for M2

Sections, symbols and relocatable values are all the compiler needs. Macros and inclusion could wait. But hand-written start-up code and runtime routines also have to be assembled and linked in M2, and they are easier to write with them.

### An absolute `.org`

The current `.org` sets the address directly. In a relocatable object, addresses are not known until linking, so `.org` can only set an offset in the section, as in the GNU assembler.

## Consequences

- Programs of milestone M1 assemble to the same images, except those that used `.org`. Only TAS's own tests did.
- Undefined labels are no longer always errors: in an object they become external symbols, and the linker reports any that stay undefined.
- Diagnostics name the file as well as the line, since a program may span several files.
- A macro is expanded as text. An error in its body is reported at the line that invoked it.
