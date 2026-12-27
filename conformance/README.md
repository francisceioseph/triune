# Conformance suite

**Status:** Draft. Covers every instruction of the base set ([spec chapter 5](../spec/05-base-instructions.md)) and every exception it can raise, the privileged architecture of [chapter 7](../spec/07-privileged.md), the virtual memory and atomic accesses of [chapter 8](../spec/08-virtual-memory.md), and the devices and firmware services of the full platform ([chapter 9](../spec/09-platform.md#96-the-full-platform)). It also covers extension "F", the real numbers of [chapter 13](../spec/13-ternary-reals.md). Extension "B" is not covered yet.

Each program is written in the assembly language of [chapter 10](../spec/10-assembly-language.md) and checks its own results. It runs in the minimal environment of [chapter 9](../spec/09-platform.md). Any implementation of TISA can use the suite, not only TVM.

## Protocol

Each program states its expected outcome in a comment line:

| Line | Meaning |
|------|---------|
| `; expect: exit 0` | the program calls `exit` with status 0: every check passed |
| `; expect: trap <exception>` | the program stops with that exception, named as in [§5.10](../spec/05-base-instructions.md#510-exceptions) |

A program that checks values calls a routine, `check`, once per check, with the computed value in `a0` and the expected value in `a1`. `check` counts the checks in `s0`. When a value is wrong, it exits with the number of that check, so a status of *n* points at the *n*-th `CALL check` in the file. Each check is numbered in a comment.

The expected values come from the specification: its tables and examples where it has them, and otherwise from the definitions, computed with a separate program and not by hand. A program needs only the RAM of one 3⁹-tryte block, the smallest that [§9.2](../spec/09-platform.md#92-memory-map) allows.

## Programs

| File | Covers |
|------|--------|
| [arithmetic.s](arithmetic.s) | `ADD`, `SUB`, `ADDI`, `MUL`, `MULH`, wrapping at the ends of the range, the zero register |
| [division.s](division.s) | `DIV` and `REM` in the three rounding modes: the table of §5.3, ties, the ends of the range |
| [comparison.s](comparison.s) | `CMP`, `CMPI`, exact comparison of `MAX` and `MIN` |
| [shift.s](shift.s) | `SH`, `SHI`: rounding of right shifts, wrapping of left shifts, amounts of 27 or more |
| [tritwise.s](tritwise.s) | `TMIN` … `TCONS` and their immediate forms, over all nine pairs of trits |
| [memory.s](memory.s) | `LT`, `LW`, `ST`, `SW`: tryte order in a word, wrap₉ of `ST` |
| [control.s](control.s) | `JAL`, `JALR`, `B3`, `LUI`, `AUIPC` |
| [atomic.s](atomic.s) | `LR.W`, `SC.W`: success, failure, what ends a reservation, the atomic increment of §8.11 |
| [real.s](real.s) | extension "F": arithmetic, comparison, conversions, loads and stores, ∞ and NaN, against exact fractions |
| `trap-*.s` | one program per exception of §5.10 except *environment-call*, which every program uses to exit, and one for extension "F" when it is off |
| [privileged/real.s](privileged/real.s) | `FS`, and the exceptions of the loads and stores of extension "F" |
| [privileged/csr.s](privileged/csr.s) | `CSRRW`, `CSRRS`, `CSRRC`, field rules, the `sstatus` and `sie` views, `cycle` and `instret` |
| [privileged/trap.s](privileged/trap.s) | taking traps, `mcause`, `mepc`, `mtval`, `MRET`, `SRET`, modes U and S, what each mode may not do, delegation |
| [privileged/interrupt.s](privileged/interrupt.s) | software interrupts, enables, priority, vectored `mtvec`, delegation, `WFI` |
| [platform/devices.s](platform/devices.s) | the console, the timer and its interrupt, the power controller, word-only device access, the network card without a cable; run as firmware |
| [platform/interrupts.s](platform/interrupts.s) | the interrupt controller, the console's interrupt, S external in `sip`, level-triggered sources; run as a kernel |
| [platform/disk.s](platform/disk.s) | the disk: transfers both ways, failed and ignored commands, its interrupt, the end of a reservation; run as a kernel with a disk of three blocks |
| [platform/harts.s](platform/harts.s) | three harts: their numbers and timers, how the kernel starts and calls them, a fence, and one count that all of them keep |
| [platform/code.s](platform/code.s) | code that changes: by a store to the next instruction or to a running loop, by the disk, by the blitter and through a page table; run as a kernel with a disk of three blocks |
| [platform/sbi.s](platform/sbi.s) | the kernel's entry state, every firmware service, delegation, the S timer through `set_timer`; run as a kernel on [the firmware](../firmware/README.md) |
| [privileged/paging.s](privileged/paging.s) | `satp`, three-level translation, aliases, negative pages, superpages, every page fault, `A`, `D`, `SUM`, `MXR`, U and S permissions, `LR.W`/`SC.W` through translation, `SFENCE.VMA` |

## Running the suite

```bash
cargo test -p tref --test conformance
```

runs every program on TVM and on the reference model ([tref](../tref/README.md)) in lockstep: both must reach the expected outcome and agree on `pc` and every register after each instruction. The same test checks that the suite contains every opcode of the base set and every rounding mode of `DIV` and `REM`. The programs in `privileged/` run on TVM alone, because the reference model does not cover chapters 7 and 8 beyond `LR.W`, `SC.W` and the field `FS` of `mstatus`; the test checks that they contain every privileged instruction.

The programs in `platform/` run on TVM's full platform, through `cargo test -p tref --test platform`. They also state their console output in an `; output:` line, which the test checks, and may ask for a disk of *N* blocks of zeros with `; disk: N`.

To run one program by hand:

```bash
cargo run -p tas -- conformance/division.s -o division.tim
cargo run -p tvm -- division.tim; echo $?
```

## Adding a program

Name it after what it covers (`trap-` for an expected exception), give it an `; expect:` line, compute every expected value with code, and number each check in a comment.
