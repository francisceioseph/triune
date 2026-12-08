# TAS: the TRIUNE Assembler

**Status:** Draft. Assembles the language of [spec chapter 10](../spec/10-assembly-language.md) into a `TRIUNE-IMAGE 1` file ([§9.5](../spec/09-platform.md#95-program-images)) that [TVM](../tvm/README.md) runs, and disassembles images back into source.

## Usage

```bash
cargo run -p tas -- examples/fib.s -o fib.tim
cargo run -p tvm -- fib.tim
```

| Command | Effect |
|---------|--------|
| `tas SOURCE.s` | assemble, writing the image to standard output |
| `tas SOURCE.s -o FILE` | assemble into `FILE` |
| `tas -d IMAGE` | disassemble an image into source that reassembles to the same image |

Errors are reported as `file:line: error: message`, all of them at once. The exit status is 0 on success, 1 for errors in the input, 64 for a usage error and 74 for an I/O error.

The image that TAS writes lists each instruction as a `w` line, followed by a comment with its source line and its disassembly:

```
w 0h652        #   10  AUIPC a1, 0
```

## Examples

| File | What it shows |
|------|---------------|
| [examples/hello.s](examples/hello.s) | the program of §10.9; it assembles to exactly the image of §9.5 |
| [examples/fib.s](examples/fib.s) | recursion with a stack frame, `CALL`/`RET`, octet stores and decimal output: prints F(0) to F(20) |

## Design

TAS is a classic two-pass assembler ([ADR-0014](../docs/adr/0014-assembly-language.md)):

| Module | Role |
|--------|------|
| `syntax` | tokens and the structure of one line: labels, mnemonic, operands |
| `assembler` | pass 1 defines labels, expands pseudo-instructions and sizes every statement; pass 2 resolves labels, checks ranges and encodes |
| `disasm` | images back to source |

Every statement's size is known in pass 1, because `LI` accepts only numbers and `LA` is always two words, so two passes are always enough. Encoding comes from the `tisa` crate, which TVM uses too: the assembler and the emulator cannot disagree about an instruction. The tests check that TAS reproduces the words printed in the specification (§5.12, §6.13, §9.5), that disassembled code reassembles to the same image, and that the recursive Fibonacci program runs on TVM.
