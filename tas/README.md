# TAS: the TRIUNE Assembler

**Status:** Draft. Assembles the language of [spec chapter 10](../spec/10-assembly-language.md) into a `TRIUNE-IMAGE 1` file ([§9.5](../spec/09-platform.md#95-program-images)) that [TVM](../tvm/README.md) runs, or into a `TRIUNE-OBJECT 1` file ([chapter 12](../spec/12-objects-and-linking.md)) for the linker [TLD](../tld/README.md). It also disassembles images back into source.

## Usage

```bash
cargo run -p tas -- examples/fib.s -o fib.tim
cargo run -p tvm -- fib.tim
```

| Command | Effect |
|---------|--------|
| `tas SOURCE.s` | assemble, writing the image to standard output |
| `tas SOURCE.s -o FILE` | assemble into `FILE` |
| `tas -c -g SOURCE.s -o FILE.tob` | the same, with the source line of each instruction, for a debugger |
| `tas -c SOURCE.s -o FILE.tob` | assemble into an object, to be linked with `tld` |
| `tas -d IMAGE` | disassemble an image into source that reassembles to the same memory contents |

An image is the program's object linked alone, by the same code as `tld`, so a one-file program needs no separate link step. `.include` paths are relative to the including file.

Errors are reported as `file:line: error: message`, all of them at once; an error in an included file names that file, and an error in a macro body points at the statement that expanded it. The exit status is 0 on success, 1 for errors in the input, 64 for a usage error and 74 for an I/O error.

The image that TAS writes lists each instruction as a `w` line, followed by a comment with its source line and its disassembly:

```
w 0h652        #   10  AUIPC a1, 0
```

## Examples

| File | What it shows |
|------|---------------|
| [examples/hello.s](examples/hello.s) | the program of §10.9; it assembles to exactly the image of §9.5 |
| [examples/fib.s](examples/fib.s) | recursion with a stack frame, `CALL`/`RET`, octet stores and decimal output: prints F(0) to F(20) |
| [examples/linked/](examples/linked/) | two files linked by `tld`: `.global`, sections, `.bss`, `.equ`, a macro and `.include`; the example of §12.5 |

## Design

TAS is a classic two-pass assembler ([ADR-0014](../docs/adr/0014-assembly-language.md), [ADR-0020](../docs/adr/0020-assembly-sections-and-expressions.md)):

| Module | Role |
|--------|------|
| `source` | macros and `.include`, expanded as text before the passes |
| `syntax` | tokens, expressions and the structure of one line: labels, mnemonic, operands |
| `assembler` | pass 1 defines labels and constants, expands pseudo-instructions and sizes every statement in its section; pass 2 evaluates expressions, encodes, and leaves relocations for what only the linker knows |
| `disasm` | images back to source |

Every statement's size is known in pass 1, because the values that decide a size (`LI`, `.space`, `.align`, `.org`) must be absolute and known on their line, and `LA` is always two words, so two passes are always enough. An expression is either absolute or a label plus a number; the second kind becomes a relocation unless the assembler can compute it, as for a branch within one section. Encoding comes from the `tisa` crate, which TVM uses too: the assembler and the emulator cannot disagree about an instruction. The tests check that TAS reproduces the words printed in the specification (§5.12, §6.13, §9.5), that disassembled code reassembles to the same memory contents, that the recursive Fibonacci program runs on TVM, and that the two files of `examples/linked` link and run, reproducing the example of §12.5.
