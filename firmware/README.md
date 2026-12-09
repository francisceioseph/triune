# Firmware

**Status:** Draft. Implements [spec §9.10](../spec/09-platform.md#910-firmware), decided in [ADR-0025](../docs/adr/0025-full-platform-and-firmware.md).

The firmware of the full platform: the program that runs in mode M, sets up the machine and serves the kernel. It is written in TAS ([chapter 10](../spec/10-assembly-language.md)) and fits in a few hundred trytes.

| File | Contents |
|------|----------|
| [firmware.s](firmware.s) | the firmware |
| [examples/ticks.s](examples/ticks.s) | a small kernel: it prints through the firmware and takes three timer interrupts |

## What it does

At reset ([§9.9](../spec/09-platform.md#99-reset-and-loading)) the firmware:

1. points `mtvec` at its trap handler and `mscratch` at a small save area;
2. delegates to S every exception except an `ECALL` from S, and the S interrupts;
3. enables the M timer interrupt;
4. starts the kernel in S at its entry, with `a1` = `0h2000` (= 39366) and `a2` = the end of RAM. Without a kernel it prints a message and stops with status 70.

After that it runs only for two reasons:

- an **`ECALL` from S**: it performs the service in `a5` (`exit`, `putchar`, `getchar`, `set_timer`, `time`) and returns past the `ECALL`, changing only `a0`;
- the **M timer interrupt**: it sets the S timer interrupt pending and disables its own until the next `set_timer`.

Any other trap is an error: it prints a message and stops the machine with status 70.

## Running a kernel

A kernel is linked at the start of the kernel region with `--text 0h2000` ([§12.4](../spec/12-objects-and-linking.md#124-linking)):

```bash
cargo run -p tas -- firmware/firmware.s -o firmware.tim
cargo run -p tas -- --text 0h2000 firmware/examples/ticks.s -o ticks.tim
cargo run -p tvm -- --firmware firmware.tim ticks.tim
```

The last command prints:

```
Hello from mode S.
tick
tick
tick
Three ticks: bye.
```

`cargo test -p tref --test platform` runs the same kernel, and the platform's conformance programs ([conformance/platform](../conformance/README.md)), on this firmware.
