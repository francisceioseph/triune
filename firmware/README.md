# Firmware

**Status:** Draft. Implements [spec §9.10](../spec/09-platform.md#910-firmware), decided in [ADR-0025](../docs/adr/0025-full-platform-and-firmware.md).

The firmware of the full platform: the program that runs in mode M, sets up the machine and serves the kernel. It is written in TAS ([chapter 10](../spec/10-assembly-language.md)) and fits in a few hundred trytes.

| File | Contents |
|------|----------|
| [firmware.s](firmware.s) | the firmware |
| [examples/ticks.s](examples/ticks.s) | a small kernel: it prints through the firmware and takes three timer interrupts |
| [examples/echo.s](examples/echo.s) | a small kernel: it sleeps with `WFI` and copies console input to the output on each console interrupt ([§9.8](../spec/09-platform.md#interrupt-controller)) |
| [examples/monitor.s](examples/monitor.s) | the M3 demo: a monitor that runs three processes in mode U, each in its own address space, and switches between them on timer interrupts |

## What it does

At reset ([§9.9](../spec/09-platform.md#99-reset-and-loading)) the firmware:

1. points `mtvec` at its trap handler and `mscratch` at a small save area;
2. delegates to S every exception except an `ECALL` from S, and the S interrupts;
3. enables the M timer and software interrupts;
4. on hart 0, starts the kernel in S at its entry, with `a1` = `0h2000` (= 39366) and `a2` = the end of RAM. Without a kernel it prints a message and stops with status 70. The other harts wait until the kernel starts them.

After that it runs only for three reasons:

- an **`ECALL` from S**: it performs the service in `a5` (`exit`, `putchar`, `getchar`, `set_timer`, `time`, `harts`, `start_hart`, `call_hart`, `fence`) and returns past the `ECALL`, changing only `a0`;
- the **M timer interrupt**: it sets the S timer interrupt pending and disables its own until the next `set_timer`;
- the **M software interrupt**, with which another hart calls: it sets the S software interrupt pending if that was asked, and executes `SFENCE.VMA`.

Any other trap is an error: it prints a message and stops the machine with status 70.

The interrupt controller and the disk ([ADR-0026](../docs/adr/0026-interrupt-controller-and-disk.md)) need nothing from the firmware: the controller raises S external, which the firmware already delegates, and the kernel reaches both devices itself.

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

## The M3 demo

[examples/monitor.s](examples/monitor.s) is a monitor in mode S. It builds page tables for three processes ([chapter 8](../spec/08-virtual-memory.md)), runs them in mode U, saves and restores all their registers on each trap, and switches to the next process on every timer interrupt. A process asks it to write to the console with `ECALL`; the monitor copies the buffer with `SUM` set, after checking that the buffer lies in the process's own pages.

- A and B run the same program, from the same physical page, at the same virtual address, each with its own stack.
- C first asks the monitor to write out the monitor's own memory, which is refused, and then reads it directly. The monitor's pages have `U` = 0, so the load raises a page fault, and the monitor stops C.

```bash
cargo run -p tas -- --text 0h2000 firmware/examples/monitor.s -o monitor.tim
cargo run -p tvm -- --firmware firmware.tim monitor.tim
```

```
[monitor] starting A, B and C, each in its own address space
A1
B1
C: asking the monitor to write out its own memory
A2
B2
C: refused with EFAULT; reading it directly instead
[monitor] C stopped: scause 15, stval 39366
B3
A3
[monitor] B exited with status 0
[monitor] A exited with status 0
[monitor] every process has finished
```

The interleaving comes from the timer: TVM counts time in instructions, so it is the same on every run.

`cargo test -p tref --test platform` runs these kernels, and the platform's conformance programs ([conformance/platform](../conformance/README.md)), on this firmware.
