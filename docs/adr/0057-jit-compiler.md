# ADR-0057: Put off a compiler of hot blocks to x86-64 machine code in TVM, and keep its design

- **Status:** Accepted
- **Date:** 2026-12-18
- **Affects:** TVM (does not affect the specification)

TVM has no just-in-time compiler (JIT), and this ADR decides not to build one now. It keeps the measurements and the design for the next time the question comes up.

## Context

With the basic blocks of [ADR-0056](0056-basic-blocks.md), TVM runs Triune OS at about 120 to 150 million instructions a second. Each instruction still costs a jump to the code that handles it, and reads its registers and operands from memory. QEMU avoids both: it translates a block once into machine code of the host.

### What a JIT could gain

These measurements were made on a Ryzen 7 5825U. The upper bounds come from the same work written by hand in Rust and compiled with full optimization, with no dispatch at all. A JIT that translates one instruction at a time would be slower than that.

| Work | Blocks, M instructions/s | Upper bound | Ratio |
|------|-------------------------:|------------:|------:|
| the `arithmetic` loop of the benchmark | 182 | 295 | 1.6 |
| a mix like that of a shell session, with translated loads and stores | 134 | 611 | 4.6 |

The first bound is low because most of that loop's time is ternary arithmetic, such as reducing a product to 27 trits. A JIT does not remove that. The second compares the mix with the `ls` workload, which also has the kernel's traps, device accesses and cold code, so the true ratio is smaller.

**Expected gain: 2 to 3 times on Triune OS, and at most 1.5 times on arithmetic.** This is an estimate, not a measurement. It takes 10 to 14 host cycles for each instruction, where the bound has 7 and blocks take about 32.

### How much must be compiled

Most blocks of a session run a few times, and most instructions come from few blocks:

| Session | Instructions | Blocks | Blocks that run 16 times or more | Their share of the instructions |
|---------|-------------:|-------:|---------------------------------:|--------------------------------:|
| boot | 2 394 965 | 2 674 | 602 | 98.7% |
| boot and `ls -l /bin` | 6 129 274 | 3 869 | 1 690 | 99.4% |
| boot, `ls`, `sort`, pipes | 11 106 665 | 6 346 | 2 913 | 99.3% |

A boot takes 16 ms today. Compiling every block would spend a good part of what it saves, so only blocks that have run 16 times should be compiled.

Fifteen instructions make up 93% of those that run: `ADDI`, `B3`, `SW`, `LW`, `ADD`, `CMPI`, `LT`, `JAL`, `MUL`, `BSHI`, `ST`, `WRAP`, `SUB`, `JALR` and `AUIPC`.

## Decision

**TVM does not get a JIT now.** It would be two to three times faster on work that already takes milliseconds, at the price of the guarantee that a guest cannot harm the host, code for one host only, and a compiler to maintain. Drawing, the heaviest work of the desktop the roadmap plans, is done by the blitter in native code already.

The question comes up again when a real use is measured to be too slow on blocks: for example a compiler that runs on Triune OS itself, or an animation that misses its frames because of the guest's instructions and not the blitter's. Building the JIT then takes a new ADR that supersedes this one.

## The design put off

This is what that ADR would start from. Nothing here is implemented.

### The crate and `unsafe`

- A new crate, `tjit`, holds the compiler, and is the only one with `unsafe` code. It offers a safe interface. Every other crate keeps `unsafe_code = "forbid"`.
- `unsafe` is needed in three places: to map memory, to call the code written there, and where that code reads and writes RAM, the registers and the TLB.
- There is no new dependency. `mmap`, `mprotect` and `munmap` are declared by hand: the standard library already links the C library that has them.

> **What this gives up.** Today no guest program, however hostile, can make TVM touch memory that is not its own: the Rust compiler guarantees it. With a JIT, a wrong bounds check in emitted code could let a guest write the memory of the host process.

### Memory that is never both writable and executable (W^X)

- The compiled code lives in one region of 16 MiB. It is mapped writable, and made executable with `mprotect` before it runs. It is never both.
- Blocks are compiled in groups, because each change of protection is a system call.
- When the region is full, all of it is dropped, as QEMU does.

### What is compiled

- A block that has run 16 times, as ADR-0056 defines it: registers and RAM only. It stops before any instruction that would trap or use a device, and `Hart::step` executes that one. The JIT adds no second definition of traps, devices or CSRs.
- Each instruction becomes a fixed sequence, with the guest's registers in memory. The fifteen instructions above get sequences of their own. The others call functions that use `tisa::semantics`.
- Loads and stores look in the TLB and check the bounds of RAM in the emitted code. A miss leaves the block.
- The entry of a block compares its version with that of its granule, and its length with the instructions left before the next interrupt. If either fails, the block runs in the interpreter. So code that changes and interrupts keep the rules of ADR-0056.

### One back end for each host

- The back end is a trait: emit each kind of operation, and make memory executable. The first and only one is x86-64 on Linux.
- A host without a back end uses the interpreter. AArch64 would also need its instruction cache flushed after each compilation, and some systems have rules of their own for W^X.

### The interpreter stays

- The interpreter of blocks is always built, and is what TVM uses by default. `--jit` turns the JIT on.
- TVM falls back to the interpreter if the host has no back end or refuses executable memory, and says so once.
- With `--trace`, TVM runs one instruction at a time, as today.

### Tests

1. The encoder of machine code is compared with known bytes for each form it emits.
2. Each sequence is compared with `tisa::semantics` on random and extreme operands, and with `tref` for the base set.
3. `tvm/tests/blocks.rs` compares three machines, not two: `step`, blocks and the JIT, with a threshold of one run so that everything is compiled.
4. The conformance suite, the sessions of Triune OS and the hashes of the `speed` benchmark run with the JIT on.
5. Deliberate mistakes in the compiler must be caught, as they were for ADR-0056.

### Steps, with a place to stop

1. The region of memory, the encoder, and the sequences for `ADDI`, `ADD`, `B3`, `JAL`, `LW` and `SW`, which are 68% of the instructions. **If `ls` does not run at least 1.5 times faster, stop and drop the JIT.**
2. The other nine, the threshold and the compilation in groups.
3. Only then, if measurements ask for it, guest registers kept in host registers within a block.

## Alternatives considered

### Build it now

TVM boots Triune OS in 16 ms and waits for the user most of the time. The interpreter has no `unsafe` code, runs on every host, and can be read as teaching material. A JIT would give up part of that for speed that no use asks for yet.

### More work on the interpreter

Pairs of frequent instructions executed as one, and blocks that lead to each other without a search, need no `unsafe` code. They might give another 10 to 30%: a guess from the profile, to be measured.

### Cranelift or LLVM

A compiler library would give better code and several back ends. The crates use only the standard library on purpose.

### Generate Rust or C ahead of time

A tool could translate a known kernel and its programs into source code. It could not run programs that the guest itself loads or writes, such as everything Triune OS starts from its disk.

## Consequences

- TVM stays at the speed of its blocks, without `unsafe` code, on every host.
- A program that computes for long does not get the two to three times a JIT would give.

If the JIT is built one day:

- Programs that compute for long would run two to three times faster on x86-64 Linux.
- The project would have `unsafe` code for the first time, in one crate, which every change must review with care.
- Each new instruction would have up to three forms: `step`, the block and the compiled sequence. Only the first is required.
- A failure in compiled code is harder to find than one in the interpreter.
