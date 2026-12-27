# tricc: the Tri-C Compiler

**Status:** Draft. Compiles Tri-C to TAS assembly ([spec chapter 10](../spec/10-assembly-language.md)). Tri-C is standard C under TRIUNE's Binary-in-Ternary model plus the ternary types of [spec §11.7](../spec/11-c-abi.md#117-tri-c-extensions). The output follows the C ABI of [spec chapter 11](../spec/11-c-abi.md). The design is decided in [ADR-0018](../docs/adr/0018-tricc-compiler.md) and [ADR-0022](../docs/adr/0022-tricc-design.md).

## Usage

```bash
cargo run -p tricc -- tricc/examples/demo.c -o demo.tim
cargo run -p tvm -- demo.tim
```

`tricc` works like `cc`. It compiles `.c` files, assembles `.s` files and links them with `.tob` objects and the runtime into a `TRIUNE-IMAGE 1` file for [TVM](../tvm/README.md). It uses [TAS](../tas/README.md) and [TLD](../tld/README.md) as libraries.

| Command | Effect |
|---------|--------|
| `tricc FILE… [-o OUT]` | compile, assemble and link into `OUT` (default `a.tim`) |
| `tricc -S FILE.c [-o OUT]` | stop after compiling: write `FILE.s` |
| `tricc -c FILE [-o OUT]` | stop after assembling: write `FILE.tob` |
| `tricc -g …` | write the source line of each instruction, for a debugger; the code is the same |
| `tricc -E FILE.c` | stop after preprocessing: write the C text |
| `tricc --emit=STAGE FILE.c` | write one stage: `tokens`, `ast`, `ir`, `ir-opt` or `asm` |
| `tricc -I DIR …` | search `DIR` for `#include` files |

Errors are reported as `file:line:column: error: message`, followed by the source line with a `^` under the column. An error in a header first names the chain of `#include`s that led to it, innermost first. `tricc` stops at the first error in a file. Warnings use the same form, with `warning:`. The exit status is 0 on success, 1 for errors in the input, 64 for a usage error and 74 for an I/O error.

## The language

The first version accepts the subset of ADR-0022:

- every integer type of the LP64 model of [spec §11.1](../spec/11-c-abi.md#111-data-types), with 32-bit `size_t` and `ptrdiff_t` ([ADR-0050](../docs/adr/0050-32-bit-sizes.md)), 64-bit arithmetic included, and the ternary types `__trit`, `__tryte` and `__tword` with their operators, literals and built-ins;
- `float` and `double`, in the formats of IEEE 754 and in software ([ADR-0095](../docs/adr/0095-floating-point-in-software.md)); a `long double` is a `double`;
- `__tfloat` and `__tdouble`, real numbers in balanced ternary, with the instructions of extension "F" ([spec chapter 13](../spec/13-ternary-reals.md), [ADR-0104](../docs/adr/0104-ternary-real-types.md));
- pointers, arrays (of any dimension), structures, unions, bit-fields, `enum` and `typedef` ([ADR-0094](../docs/adr/0094-the-rest-of-c.md));
- functions, pointers to functions and variadic functions (`<stdarg.h>`);
- every statement: `if`, `while`, `do`, `for`, `switch`, `goto`, `break`, `continue` and `return`;
- initializers with designators, constant ones for objects with static storage; compound literals, and string literals;
- the preprocessor of ADR-0022: `#include`, `#define` with and without parameters (`#`, `##` and `__VA_ARGS__` included), `#undef`, the conditional directives with `defined`, `#error`, `#line` (C11 §6.10.4), and `#pragma`, which is ignored.

Not yet supported: `_Complex`, inline assembly, variable-length arrays, `_Alignas`, `_Atomic` and `_Generic`. `va_arg` reads scalars only. Changing a `const` object is an error, and losing the `const` of what a pointer points to is a warning. `__attribute__((…))` has no effect, and one that would change a meaning, such as `packed`, is an error ([ADR-0073](../docs/adr/0073-c-for-ported-programs.md)). A `volatile` local lives in memory, so that its value outlives a `longjmp`; nothing else needs to track `volatile`: `tricc` never removes, merges or moves a load or a store, so every access through a pointer reaches memory in order, as a device register needs ([ADR-0027](../docs/adr/0027-executable-format.md#volatile-in-tri-c)).

### Headers and runtime

The headers are built into the compiler (`include/`): `<stddef.h>`, `<stdint.h>`, `<stdbool.h>`, `<limits.h>`, `<float.h>`, `<stdarg.h>` and `<triune.h>`. `<triune.h>` gives the limits of the ternary types and declares the runtime's functions:

| Function | Effect |
|----------|--------|
| `void __exit(int status)` | the `exit` service of [spec §9.4](../spec/09-platform.md#94-environment-calls) |
| `int __write(int fd, const void *buf, int n)` | the `write` service |
| `int __read(int fd, void *buf, int n)` | the `read` service |

The runtime is written in TAS (`runtime/`) and linked into every program. `crt0.s` defines `_start`: it rounds `sp` down to a multiple of 24, turns the registers of real numbers on, calls `main(0, 0)` and exits with its result. `rt.s` holds the functions above and the routines the compiler calls: `__tricc_copy` and `__tricc_zero` for memory, `__divdi3`, `__udivdi3`, `__moddi3` and `__umoddi3` for 64-bit division, and `__ashldi3`, `__lshrdi3` and `__ashrdi3` for 64-bit shifts. `float.c` is C: floating point in software, and the exact conversions between it and the ternary reals. Only a program that calls something of it is linked with it.

## Design

| Stage | Module | Role |
|-------|--------|------|
| lexer | `lex` | text to tokens; joins lines, decodes characters and strings to octets, or, after `L`, to characters of Unicode |
| preprocessor | `pp` | directives and macro expansion with hide sets (C11 §6.10.3.4) |
| parser | `parse` | recursive descent; scopes, declarations, statements and expressions |
| semantic analysis | `sema`, `types` | types, implicit conversions, the ternary rules of spec §11.7, constant folding |
| IR generation | `irgen` | the typed AST to SSA form; lowers C types to words |
| optimization | `opt` | copy propagation, constant folding, offsets folded into loads and stores, direct calls, dead-code elimination; out of SSA; jump threading and loop tests at the end |
| code generation | `codegen` | linear-scan register allocation, frames, branches, assembly; each function and each item of data in a section of its own, `.text.`*name* or `.rodata.`*label*, so that `tld --gc-sections` can leave out what a program does not use ([ADR-0040](../docs/adr/0040-sections-collection-and-method-pruning.md)) |

The parser calls the semantic functions as it builds each expression, because C needs types while it parses (`sizeof`, array sizes, `case` labels). The typed AST makes every implicit conversion an explicit cast, so the IR generator needs none of C's typing rules.

**SSA construction.** Each scalar local whose address is never taken is an SSA variable. The IR generator builds SSA form directly from the AST with the algorithm of Braun et al., *Simple and Efficient Construction of Static Single Assignment Form* (CC 2013). Writing a variable records its value in the current block. Reading it looks the value up through the predecessors and creates φ functions where control merges. Copy propagation then removes the trivial φ functions. Other locals live in stack slots.

**Lowering.** An IR value is one word, or a ternary real. A binary value is wrapped to its type after each operation (`WRAPU`, `WRAPS`, `BMULU`, `BMULS`), and a `__tryte` or `__trit` result is wrapped to its trits with two shifts. A 64-bit value is two IR values, its 32-bit halves, and is added, subtracted and multiplied inline as in [spec §6.11](../spec/06-binary-extension.md#611-values-wider-than-32-bits-informative). Comparisons use `CMP` and branches use one `B3`. A `switch` is a balanced ternary search: each `B3` sends control below, to, or above one case value.

**Out of SSA.** Critical edges are split, and each φ function becomes a parallel copy at the end of each predecessor, ordered so that no value is overwritten before it is read.

**Addresses.** The address of a stack slot is an operand, like a constant: it takes no register, and a load or store of the slot is one instruction on `sp`. A constant offset joins the load or store that uses the sum. A call through the address of a symbol, which a cast of a function gives, becomes a direct call. The address of a symbol that is used once is loaded just before its use, so it does not wait in a register across a call.

**After SSA.** A jump to a block that only jumps goes on to its target. A jump to a short block that ends in a branch, such as the test of a loop, is replaced by a copy of the block.

**Register allocation.** Registers are assigned by linear scan (Poletto and Sarkar, *Linear Scan Register Allocation*, TOPLAS 1999). Each value has one live range, computed from block liveness. A value live across a call gets `s0`–`s9`. Other values prefer `t0`–`t3`, then `a0`–`a5` where those registers carry no arguments or results. A value that arrives as a parameter or a result, or leaves as an argument or a result, takes the register that carries it when the two lives allow it, and a copy prefers the register of its source. `t4` and `t5` are scratch registers for spilled values and large constants. When no register is free, the interval that ends last is spilled to a stack word. The ternary reals are a class of values of their own, and the scan runs once for each class, with the same rules: `g1`–`g13` across calls, then `f7`–`f11`, then `f1`–`f6`, with `f12` and `f13` as scratch registers and two words for a spill. A real constant is `f0`, a small integer converted by `WTOF`, or a doubleword in `.rodata`.

**Epilogues.** A function that saves more than one register has one epilogue. Its later `return`s jump to it.

**Branches.** `B3` reaches 121 instructions. Each branch is laid out short if all its targets are in reach in the layout with every branch long, and otherwise as a `B3` to a few `J` instructions that follow it.

### The IR as text

`--emit=ir` and `--emit=ir-opt` print the IR in this form:

```
data __str0 .rodata size 3 align 1
  [0] .ascii "hi\x00"
function sum
b0:
  %0 = param 0
  %1 = param 1
  jump b1
b1:
  %2 = phi b0: 0, b3: %12
  %4 = phi b0: 0, b3: %10
  b3 %2, %1, b2, b4, b4
b2:
  %6 = mul %2, 4
  %7 = add %0, %6
  %8 = lo32s 0(%7)
  …
b4:
  ret %4
```

| Form | Meaning |
|------|---------|
| `%n` | a value: one word, defined once |
| `bN:` | a basic block; `b0` is the entry |
| `%n = op a, b` | an operation of TISA, named by its mnemonic in lower case (`add`, `cmp`, `bmulu a, b 32`, `div`, `rem.f` …) |
| `%n = wrapu32 a`, `wraps8 a` | `WRAPU` / `WRAPS` to a width |
| `%n = addr sym+off`, `frame k+off` | the address of a symbol, or of stack slot `k`; `frame k+off` is also an operand |
| `%n = lo32u off(a)`, `sw v, off(a)` | loads and stores, named like their instructions |
| `%n, %m = call f(args)`, `call *%p(args)` | a call; the arguments are words, as spec §11.5 assigns them |
| `%n = param i`, `vabase` | incoming argument word `i`; the address of the saved `a0` of a variadic function |
| `%n = fadd.d a, b`, `fcmp a, b`, `ftow a`, `wtof.w a` | an operation on reals, cut to a doubleword (`.d`) or a word (`.w`); `real h:l` is a constant, by its two words |
| `%n = fld off(a)`, `fsw v, off(a)` | loads and stores of reals |
| `%n = param real i`, `param stack i d` | incoming real argument `i`; one at word `i` of the stack |
| `%n = phi bP: x, …` | the value from the predecessor control came from |
| `jump bN`, `b3 a, b, bL, bE, bG`, `ret a, b` | terminators; `b3` goes to the block for less, equal or greater |

The IR is internal to `tricc`. Its form may change without an ADR (ADR-0022).

## Tests

- Unit tests check the lexer, the preprocessor, literal types, layouts, the ternary typing rules, constant folding and the ordering of parallel copies.
- `tests/programs.rs` compiles C programs, links them with the runtime and runs them on TVM. Each test checks the output and exit status. The programs cover arithmetic, recursion, pointers, arrays, strings, structures, statics, `switch` and `goto`, 64-bit arithmetic, the ternary types, function pointers, stack arguments, variadic calls and register spills.
- `tests/reals.rs` does the same for the ternary reals: operators, more live values than registers, arguments of every kind, and conversions of random numbers, which `tisa::real` checks.
- `tests/cli.rs` runs the `tricc` command at each stage and runs the M2 demo, `examples/demo.c`, checking its whole output.
