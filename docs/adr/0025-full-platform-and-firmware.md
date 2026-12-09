# ADR-0025: Define a full TVM platform with a console, a timer, a power device and firmware in TAS

- **Status:** Accepted
- **Date:** 2026-12-09
- **Affects:** spec chapters 9 and 12, TVM, TAS and TLD, a new `firmware/` directory, conformance tests

## Context

Milestone M3 ends with a monitor that takes timer interrupts and runs a user program in its own address space ([roadmap](../architecture/roadmap.md#m3-privileged-architecture)). Chapters 7 and 8 give it modes, traps and translation ([ADR-0023](0023-privileged-architecture.md), [ADR-0024](0024-virtual-memory-and-atomics.md)). What is still missing is a machine to run on: devices, a reset state, a way to load a kernel, and the software that runs in M.

Chapter 9 defines only the minimal environment ([ADR-0013](0013-minimal-tvm-environment.md)). There, TVM services `ECALL` itself and no device exists.

The project owner settled these points in earlier rounds of questions:

- the minimal environment stays, next to a full platform;
- the hart resets in M and runs firmware, written in TAS, that offers services to the supervisor, as RISC-V's SBI does;
- the timer's `time` and `timecmp` are memory-mapped; pending and enabled interrupts are CSRs;
- the M3 platform has a console and a timer. The interrupt controller and the block device wait for M4.

This ADR proposes everything below those choices: the memory map, the device registers, the reset state, how TVM loads firmware and a kernel, the firmware's services and the state in which it starts the kernel. It adds a third device, a power controller, so that software in M can stop the machine.

## Decision

### Two platforms

Chapter 9 defines two platforms. The **minimal environment** (§9.1 to §9.5) does not change. The **full platform** adds devices and firmware. TVM runs the minimal environment by default and the full platform when it is given firmware.

### Memory map of the full platform

| Physical addresses | Contents |
|--------------------|----------|
| `0hQ00` (= −6561) … −4 375 | power controller (page −3) |
| `0hU00` (= −4374) … −2 188 | timer (page −2) |
| `0hX00` (= −2187) … −1 | console (page −1) |
| 19 683 … 39 365 | RAM reserved for firmware: `0h1000` (= 19683) to `0h2000` (= 39366) − 1 |
| 39 366 … 19 683 + *S* − 1 | RAM for the kernel |

RAM is placed and sized as in the minimal environment. Each device has its own page, so a kernel can map one device without the others. The rest of the address space is not backed.

### Device registers

- Every device register is a **word** at an address that is a multiple of 3.
- Only `LW`, `SW`, `LR.W` and `SC.W` may access a register. A tryte access, an octet access, an instruction fetch or a page-table read from a device address raises an access fault. So does any address of a device page that holds no register.
- **Reading a register has no side effect.** Only writes change a device.

### Console

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `TX` | 0 | a value in 0 … 255 sends that octet to the output; other values are ignored |
| 3 | `RX` | the next input octet, or −1 when input has ended | any value consumes the octet that `RX` shows |

The console raises no interrupt in M3. An implementation MAY wait for input when `RX` is read.

### Timer

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `TIME` | the number of ticks since reset | ignored |
| 3 | `TIMECMP` | the compare value | sets it |

- `mip` trit 4 (M timer) is 1 exactly when `TIME` ≥ `TIMECMP`.
- `TIMECMP` is 3 812 798 742 493, the largest word, at reset, so no timer interrupt is pending.
- On TVM, `TIME` advances by 1 for every instruction the hart starts, and for every interrupt it takes. Runs are therefore deterministic.

### Power controller

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `EXIT` | 0 | stops the machine; the host exits with status wrapU(value, 8) |

### Reset and loading

- TVM loads a **firmware** image, which must lie entirely in the firmware region, and optionally a **kernel** image, which must lie entirely in the kernel region.
- At reset the hart is in M, every CSR is 0, `pc` is the firmware's entry, and every register is 0 except: `a0` = the hart's number (0), `a1` = the kernel's entry (0 without a kernel), `a2` = the first address above RAM.
- An `ECALL` from M is an ordinary trap: nothing services it.
- If a trap would go to an `xtvec` of 0, TVM stops and reports it, as in the minimal environment.

### Linking at another address

[§12.4](../../spec/12-objects-and-linking.md#124-linking) places `.text` at `0h1000`, where the firmware goes. The linker gets an **origin** option, `0h1000` by default, so that a kernel can be linked at `0h2000`. `tas` and `tld` take it as `--text ADDRESS`.

### Firmware

The repository holds a firmware written in TAS, in `firmware/`. The specification defines its interface, so that other firmware can replace it.

**Starting the kernel.** The firmware enters the kernel at its entry address, in mode S, with:

- `satp` = 0, `sstatus` = 0, `sie` = 0;
- `a0` = the hart's number, `a1` = 39 366 (the first address of the kernel region), `a2` = the first address above RAM;
- every exception that S may handle delegated to S: `medeleg` has trits 1 to 9 and 12 to 16. Only *environment-call* from S comes to M;
- the S interrupts delegated: `mideleg` trits 1, 3 and 5.

**Services.** The kernel calls the firmware with `ECALL` from S, with the service number in `a5`, arguments in `a0` … `a4`, and the result in `a0`, as in the minimal environment. The firmware changes no other register.

| `a5` | Service | Arguments | Result in `a0` |
|-----:|---------|-----------|----------------|
| 1 | `exit` | `a0` = status | does not return |
| 4 | `putchar` | `a0` = octet | 0, or −22 (`EINVAL`) if `a0` is not in 0 … 255 |
| 5 | `getchar` | | the next input octet, or −1 when input has ended |
| 6 | `set_timer` | `a0` = a value of `TIME` | 0 |
| 7 | `time` | | `TIME` |

- Service 1 keeps the number and meaning of the minimal environment's `exit`. Numbers 2 and 3 stay free: the firmware cannot read the kernel's buffers through its translation.
- Any other number returns −38 (`ENOSYS`).
- `set_timer` clears the S timer interrupt and asks for one when `TIME` reaches the value. The firmware implements it with the M timer: when that interrupt arrives, it sets `mip` trit 3 (S timer) and disables its own interrupt until the next `set_timer`.
- A trap that reaches M other than these (an exception in the firmware, an `ECALL` from M) stops the machine through `EXIT` with status 70, after a message on the console.

## Alternatives considered

### Firmware built into TVM

TVM could implement the services itself, as it does in the minimal environment. But then the trap path from S to M, delegation and the M timer would never run as software, and the platform would teach less. The firmware is a small program that a reader can step through.

### A read that consumes console input

A real UART consumes a byte when its data register is read. Then every read is an action: a debugger, a speculative read or a retried instruction would lose input. A separate write that consumes keeps reads free of effects, which is simpler to specify and to emulate.

### Time from the host clock

Real time is what a real timer counts. But a test that depends on the host's speed would fail at random. Counting instructions makes every run repeat exactly; a later platform can define a real frequency.

### Devices at positive addresses

RISC-V platforms put devices below RAM at positive addresses. Negative physical addresses are free in TRIUNE, and putting devices there leaves all positive addresses for memory, with address 0 still unbacked.

### Console and timer through the firmware only

The kernel could be denied direct access to the devices. The devices stay visible in the physical map so that the firmware is not the only way to reach them, but the services let a kernel run without mapping them.

### No power controller

Without it, software in M has no way to stop TVM: there is no environment to take an `ECALL`. A one-register device is the simplest way out, and QEMU's `virt` machine has a similar one.

## Consequences

- Chapter 9 grows from the minimal environment to two platforms. Its sections §9.1 to §9.5 keep their numbers. Chapter 12 gains the origin option.
- TVM gains devices on its bus and a second way to start. A device register is read and written as one word, so the bus must handle word accesses as well as trytes.
- The firmware is the first program in the repository that runs in M under real conditions. A kernel for the M3 demo can now be written against its services.
- No physical memory protection exists: the kernel can overwrite the firmware. That is acceptable for a teaching platform, and recorded as an open question.
- The console has no interrupt until the interrupt controller of M4 arrives, so a kernel must poll for input.
