# TVM: the TRIUNE Virtual Machine

**Status:** Draft. Runs TISA programs (base set, extension "B", the privileged architecture of [chapter 7](../spec/07-privileged.md), and the virtual memory and atomic accesses of [chapter 8](../spec/08-virtual-memory.md)) in the minimal environment of [spec chapter 9](../spec/09-platform.md), or firmware and a kernel on its full platform.

## Running a program

```bash
cargo run -p tvm -- examples/hello.tim
```

prints `Hello, world!`. The program is a `TRIUNE-IMAGE 1` text file ([§9.5](../spec/09-platform.md#95-program-images)); [examples/hello.tim](examples/hello.tim) is the example of the specification. The `.tim` extension is only a convention of this repository.

| Option | Meaning |
|--------|---------|
| `--firmware <FILE>` | run the full platform with this firmware; the image argument, if given, is the kernel ([firmware/](../firmware/README.md)) |
| `--disk <FILE>` | attach this disk image to the full platform ([§9.8](../spec/09-platform.md#disk-images)); its writes reach the file at once |
| `--disk-latency <N>` | let each transfer of the disk take *N* ticks of the timer ([ADR-0087](../docs/adr/0087-a-disk-that-takes-time.md)); 0 by default |
| `--cable <DIR>` | join the full platform to the others that name the same folder ([§9.8](../spec/09-platform.md#network-card), [ADR-0116](../docs/adr/0116-network-card-and-cable.md)) |
| `--epoch <SECONDS>` | the real-time clock's time at reset, in seconds since 1970 ([§9.8](../spec/09-platform.md#real-time-clock)); the host's time by default |
| `--harts <N>` | how many harts the full platform has, 1 to 9, which take turns ([§9.8](../spec/09-platform.md#timer)); 1 by default |
| `--realtime` | `TIME` follows the host's clock and `WFI` waits for real ([§9.8](../spec/09-platform.md#timer), ADR-0046); by default `TIME` counts instructions, so that runs repeat |
| `--ram <TRYTES>` | RAM size, a multiple of 19 683; default 14 348 907 |
| `--max-steps <N>` | stop after *N* instructions |
| `--trace` | print the address, word and disassembly of each instruction to standard error |

TVM exits with the program's `exit` status. Its own failures use the statuses of BSD's `sysexits.h`:

| Status | Meaning |
|-------:|---------|
| 64 | usage error |
| 65 | the image is invalid or does not fit the machine |
| 70 | the program raised an exception; TVM reports it, `pc`, the instruction word and the registers |
| 74 | host I/O error |
| 75 | `--max-steps` was reached |

## Design

The crates here that TVM is built and tested with are six. **`tisa`** is the architecture as a library: values, notation, registers, opcode map, encoding, strict decoding and the semantics of every computation, as pure functions with no state and no I/O. **`tvm`** adds state and I/O on top of it. **`tas`**, the [assembler](../tas/README.md), also builds on `tisa`, so the emulator and the assembler cannot disagree about an encoding. **`tld`**, the [linker](../tld/README.md), combines the objects the assembler writes; the object format itself is in `tisa`. **`tricc`**, the [C compiler](../tricc/README.md), compiles Tri-C to assembly and uses `tas` and `tld` to build program images. **`tref`**, the [reference model](../tref/README.md), recomputes every base instruction trit by trit, without `tisa::semantics`, and is the oracle that TVM is tested against.

```
tisa   ternary ─ notation ─ reg ─ opcode ─ instruction ─ codec ─ semantics ─ image
                                                │                    │          │
tvm    bus ─ access ─ trap ─────────────────── hart ─── env ─── machine ─── main (CLI)
                                                                    │
tas    syntax ─ assembler ─ disasm ─ main (CLI) ────────────────────┘ (via tisa)
```

| Module | Role | Spec |
|--------|------|------|
| `tisa::ternary` | `Trit`, `Tryte`, `Word`; values stored as integers ([ADR-0004](../docs/adr/0004-emulator-value-representation.md)) | ch. 1 |
| `tisa::notation` | `0t`, `0h` and decimal literals | §1.4 |
| `tisa::opcode` | the opcode map, declared once in one table | §5.2, §6.4 |
| `tisa::instruction`, `tisa::codec` | typed instructions; `decode` and `encode` are inverse | ch. 4 |
| `tisa::semantics` | what every computation produces | ch. 5, 6 |
| `tisa::privileged` | modes, CSR numbers and field rules, trap codes, `CSRRS`/`CSRRC` set and clear | ch. 7 |
| `tisa::paging` | pages, `satp`, page-table entries, permissions and the walk, over a memory the caller supplies | ch. 8 |
| `tisa::image` | the image format: parsing and writing | §9.5 |
| `tvm::bus` | the `Bus` trait (tryte and word reads and writes) and `Ram` | ch. 3, §9.8 |
| `tvm::access` | fetches, word and octet accesses through translation, with alignment and fault order | §3.3, §5.7, §6.9, §8.9 |
| `tvm::csr` | the CSRs of a hart, with the `sstatus`, `sie` and `sip` views | §7.2–§7.6 |
| `tvm::hart` | registers, `pc`, mode, the reservation of `LR.W`, fetch–decode–execute, taking traps and interrupts | ch. 2, 5, 7, 8 |
| `tvm::block` | basic blocks: decoded instructions ready to run, kept by physical address, and what makes one stale ([ADR-0056](../docs/adr/0056-basic-blocks.md)) | §3.4 |
| `tvm::env` | the `Environment` trait and the minimal environment's `ECALL` services | §9.4 |
| `tvm::image` | loading an image into RAM: entry point, bounds, overlaps | §9.5 |
| `tvm::device` | the console, timer, power controller, interrupt controller, disk and real-time clock; `HostInput`, which reads standard input on a host thread | §9.8 |
| `tvm::screen` | the screen, whose blitter runs lists of commands, its cursor, and the pointer's queue of events; `Picture`, what the screen shows, as RGB for a host window | §9.8 |
| `tvm::platform` | the full platform: RAM and devices on one bus, firmware and kernel loading, the timer interrupt and S external | §9.6–§9.9 |
| `tvm::machine` | a hart, RAM and an environment, reset from an image; services `ECALL` from M and delivers other traps | §9.2–§9.4 |

Principles the code follows:

- **The specification is the authority.** Every module cites the section it implements, and the tests check the tables and worked examples of the specification: the division table, the opcode values, the hello-world image, the sum of §5.12 and the FNV-1a hash of §6.13, which TVM runs end to end.
- **Make invalid states unrepresentable.** A `Word` is always in range, a `Reg` is always one of 27, an `Imm15` always fits 15 trits, and an `Instruction` is always encodable. Strict decoding ([ADR-0005](../docs/adr/0005-opcode-map-and-strict-decoding.md)) makes `decode` and `encode` a bijection, which a test checks on 200 000 random words.
- **A pure core, an imperative shell.** Semantics are pure functions in `tisa`; the hart only moves values. A trapping instruction is detected before any write, so it has no effect, as §5.10 requires.
- **Small traits at the seams.** `Bus` lets devices join RAM later; `Environment` lets Triune OS replace the minimal environment; `MinimalEnv` is generic over its streams so tests run programs against in-memory buffers.
- **No dependencies.** The crates use only the standard library, which keeps the code readable as teaching material and the build reproducible.
- **One definition of an instruction.** `Hart::step` defines each instruction in full. Blocks of decoded instructions run only what registers and RAM decide, and leave the rest to `step` ([ADR-0056](../docs/adr/0056-basic-blocks.md)).
- **Caches that never change behavior.** The hart caches decoded instruction words, and keeps a TLB of 512 leaf entries keyed by root table and virtual page, which `SFENCE.VMA` empties (§8.10). Permissions are checked on every access from the cached entry, which holds them for every mode, `SUM` and `MXR`.

## Speed

`cargo bench -p tos --bench speed` runs five workloads that repeat exactly and prints their speed in instructions a second. It also prints a hash of the final state (registers, counters, `TIME`, console output and RAM): an optimization must change neither the hash nor the number of instructions. The sources are in [os/benches/](../os/benches/speed.rs).

The baseline, before any work on speed, was measured on 2026-12-18 on a Ryzen 7 5825U, as the median of 5 runs:

| Workload | Instructions | Time (s) | Million instructions/s | State |
|----------|-------------:|---------:|-----------------------:|-------|
| `boot`: boot Triune OS and exit | 2 393 346 | 0.318 | 7.53 | `da8019226db4617a` |
| `ls`: boot, `ls -l /bin`, exit | 5 990 079 | 0.789 | 7.59 | `36f4b2f132b42b72` |
| `arithmetic`: a loop with no memory access | 22 000 016 | 2.676 | 8.22 | `72fffea4f54c5a91` |
| `memory`: a loop of loads and stores | 20 076 613 | 2.801 | 7.17 | `8f7ff3038d4acec0` |

The state and count of `boot`, `ls` and `draw` also change when Triune OS itself changes. Where the time of `ls` went, from `perf`:

| Phase | Share |
|-------|------:|
| fetch: translate `pc` | 24.9% |
| loads and stores | 16.9% |
| platform: timer, interrupt and error checks | 13.5% |
| the rest of `Hart::step` | 13.1% |
| execute, other than the values | 10.5% |
| fetch: read the word | 6.7% |
| building the translation context | 5.3% |
| the cache of decoded words | 3.5% |
| counters | 3.2% |
| the values of `tisa::semantics` | 2.4% |

Each step of the first round, in million instructions a second. The columns add up from left to right, and come from one series of interleaved runs each, so compare a step with the one before it:

| Workload | Baseline | 64-bit values | TLB and accesses | Devices on change | One unit (LTO) | Trits as masks |
|----------|---------:|--------------:|-----------------:|------------------:|---------------:|---------------:|
| `boot` | 7.1 | 8.1 | 21.2 | 24.2 | 39.9 | 39.9 |
| `ls` | 7.1 | 8.1 | 21.1 | 24.7 | 39.4 | 40.5 |
| `arithmetic` | 7.8 | 8.6 | 16.2 | 18.1 | 22.3 | 51.9 |
| `memory` | 6.8 | 7.8 | 24.9 | 28.1 | 50.8 | 50.2 |

After the round, as the median of 7 interleaved runs of each build:

| Workload | Baseline | Now | Times faster |
|----------|---------:|----:|-------------:|
| `boot` | 7.14 | 40.57 | 5.7 |
| `ls` | 7.12 | 40.20 | 5.6 |
| `arithmetic` | 7.67 | 53.40 | 7.0 |
| `memory` | 6.84 | 48.38 | 7.1 |

- **64-bit values.** `Word` computes in `i64`. Only `MULH`, `SH` and the binary products still need 128 bits.
- **TLB and accesses.** A TLB entry holds the physical page and one bit for each access that each context allows, so a hit tests one bit. The CSRs keep `satp.PPN`, `SUM` and `MXR` ready. Loads and stores no longer allocate.
- **Devices on change.** The platform asks the devices for interrupts, errors and `EXIT` only after software used a register, or when the host may have given input. `HostInput` is asked every 256 instructions; an input that a test scripts is still asked before every instruction, so it arrives at the same one as before.
- **One unit.** The release profile links with LTO and one code generation unit for each crate, so the functions of `tisa` are inlined into the loop of `tvm`. The table shows fat LTO. The profile uses thin LTO, which is within 3% of it and rebuilds after a change to `tvm` in 10 s instead of 21 s; without LTO it took 3 s.
- **Trits as masks.** The tritwise operations work on two masks of 27 bits, converted through tables of a tryte ([ADR-0004](../docs/adr/0004-emulator-value-representation.md)).

The second round runs basic blocks ([ADR-0056](../docs/adr/0056-basic-blocks.md)). These are the medians of 7 interleaved runs of three builds of TVM, all with the Triune OS of milestone M14, so `boot` and `ls` have other counts than above:

| Workload | Baseline | First round | Blocks | Times faster than the baseline |
|----------|---------:|------------:|-------:|-------------------------------:|
| `boot` | 7.06 | 41.29 | 119.75 | 17.0 |
| `ls` | 7.13 | 41.13 | 130.40 | 18.3 |
| `arithmetic` | 8.05 | 54.19 | 178.86 | 22.2 |
| `memory` | 6.98 | 49.33 | 145.48 | 20.8 |

What made blocks faster, in million instructions a second on `ls`: a first version, 96; the most frequent instructions with a jump of their own and their memory accesses inlined, 109; no division to find a block or to translate an address in the same page, 128; fewer looks at the host, 130. Giving instructions a jump of their own *without* inlining their accesses was slower, 96.

With a window open (`tos run --display`) and the machine busy, TVM ran as fast as without one: 125 and 124 million instructions a second. Publishing a picture takes the machine's thread 0.02 ms, 60 times a second. That was with a screen of 640 × 480 pixels; with one of 1024 × 768 ([ADR-0061](../docs/adr/0061-a-larger-screen.md)), copying the picture takes 2.2 times as long.

The third round is about drawing. A fifth workload, `draw`, drags a window with a shadow and eight letters through 400 frames, each a list of 12 commands: 12 253 047 instructions, state `46f2cd2d09a987a9`. Its time includes the blitter's own work, which is not counted in instructions. Each column adds to the one before, as the median of 7 interleaved runs of each build:

| Workload | Before | Only the rows drawn | Faster blending |
|----------|-------:|--------------------:|----------------:|
| `draw` | 44.56 | 78.04 | 112.41 |

- **Only the rows drawn.** A list that drew made every block be decoded again. Now the blitter names the rows it writes, and only the blocks in them are.
- **Faster blending.** The channels of a pixel are the digits in base 27 of its value plus 9841, which is never negative, so a host divides it fast.

The other workloads did not change. The window improved too, measured while `paint` runs and the mouse moves, as the median of 6 s:

| | Before | Now |
|--|-------:|----:|
| from an event of the mouse to its picture sent to the X server | 31 ms | 13 ms |
| a picture's pixels to colors | 4.0 ms | 0.32 ms |

The thread that paints now waits for a picture, where it looked for one every 16 ms, and a table gives each pixel's color. Of the 13 ms that are left, most is the wait for the next of the 60 pictures a second.

## Not yet implemented

- A debugger for `EBREAK` (it stops the machine, as §9.4 allows).
- `WFI` is a no-op, as §7.8 allows: a kernel that waits for input spins on it, and the host thread of `HostInput` delivers input meanwhile.
- A disk transfer finishes before the next instruction, as §9.8 allows.
- A list of the blitter finishes before the next instruction, as §9.8 allows. The pointer takes in the host's events every 256 instructions, and while a `WFI` waits.
