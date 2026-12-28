# `tdb`

**Status:** Draft. A debugger for [Triune OS](../os/README.md) that goes back in time ([ADR-0120](../docs/adr/0120-a-debugger-that-goes-back.md)).

`tdb` has a whole machine inside it: [TVM](../tvm/README.md) with the firmware, the kernel and the disk that `tos` built. Without real time a run repeats exactly, so `tdb` can go to any moment of it, before or after the present one.

```bash
cargo run --release -p tos
cargo run --release -p tdb
```

The first command builds the system into `os/build`, with its [maps](../spec/12-objects-and-linking.md#128-maps). `tdb` writes nothing there. [Tutorial 4](../docs/tutorial/04-find-a-bug-backwards.md) finds a bug with it, step by step.

## Commands

Time goes by **events**: an instruction, or an interrupt that is taken.

| Command | Does |
|---------|------|
| `c [N]`, `rc` | Runs to the next stop, or back to the one before. `c` also returns when no program has run for a second |
| `s`, `n`, `si`, `fin` | To the next line, the same over calls, one instruction, until the caller. A number after the first three repeats them |
| `rs`, `rn`, `rsi` | The same steps backwards |
| `goto N` | To event `N` |
| `who E` | To just before the event that changed `E` last |
| `b PLACE`, `watch E` | Stop before an instruction, or after `E` changes |
| `d [N]`, `info` | Forget a stop, or all. Say the stops, and where each hart is |
| `p E`, `p/x E`, `p/t E` | The value of an expression, the last two in heptavintimal and in ternary |
| `bt`, `regs`, `l [PLACE]`, `dis [PLACE [N]]`, `x PLACE [N]` | Calls, registers, source, instructions, words of memory |
| `type T`, `out` | Types at the console, `\n` for Enter and `\x03` for Ctrl-C. Shows all that it wrote |
| `hart N`, `help`, `q` | Look at another hart, all commands, leave |

A `PLACE` is a function, `FILE:LINE` or `*ADDRESS`. `ls!main` and `libc!malloc` are those of one program or library. An expression is C over global variables, as the source file at `pc` sees them, with registers as `$a0`: `p *harts[0].thread->proc`.

The commands come from standard input, so a file of them is a script, and its output is the session.

## Design

| Module | Holds |
|--------|-------|
| [`session`](src/session.rs) | The machine and its past: copies, what was typed, going to an event, searching back |
| [`eval`](src/eval.rs) | Expressions: `tricc` parses them, and the tree is walked over the machine's memory |
| [`view`](src/view.rs) | What a hart sees: the page tables, which process runs, names, lines and the calls on its stack |
| [`debugger`](src/debugger.rs) | The commands |

- **Stops are checked from outside.** No instruction is replaced by `EBREAK`, so the machine runs as it does without `tdb`.
- **A stop in a program waits for the page.** The first jump to a page that is not in memory faults, and the hart comes to the instruction again. `tdb` stops the second time.
- **The stack is read by its code.** A function takes its room with its first instruction and then stores `ra`. `tdb` reads those instructions to find each caller, so frames need no tables.

## Limits

- Local variables have no names, since the compiler moves them ([ADR-0119](../docs/adr/0119-names-and-lines-for-a-debugger.md)). `regs` and `dis` show where they are.
- Expressions are those of C. A program in TObjC can be stepped by its lines, and its stack read.
- The kernel keeps 15 characters of a program's name, so two longer names that begin alike would be mixed up.
