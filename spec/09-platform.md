# 9. Platform

**Status:** Draft. The full platform is decided in [ADR-0025](../docs/adr/0025-full-platform-and-firmware.md); its interrupt controller and disk in [ADR-0026](../docs/adr/0026-interrupt-controller-and-disk.md).

A **platform** is everything around the processor that software can observe: which addresses hold memory, the state of the machine when it starts, how a program is loaded, and how it talks to the outside world. This chapter defines the two platforms that TVM provides:

- the **minimal environment** (§9.1 to §9.5), which runs one program and services its `ECALL`s itself;
- the **full platform** (§9.6 to §9.11), with devices, firmware in mode M and a kernel in mode S.

TVM runs the minimal environment unless it is given firmware.

## 9.1 The minimal environment

The **minimal environment** runs one program with no operating system, no firmware and no devices. It exists so that TVM, the assembler, the compiler and the conformance tests can run programs without the full platform. Programs reach the outside world only through environment calls (§9.4), which TVM services itself.

The program runs in mode M and may use the privileged architecture of [chapter 7](07-privileged.md), for example to test traps (§9.4).

> **Note.** This plays the role that a "proxy kernel" or semihosting interface plays for other ISAs. Once Triune OS exists, programs will make the same `ECALL`s to the kernel instead ([ADR-0013](../docs/adr/0013-minimal-tvm-environment.md)).

## 9.2 Memory map

| Addresses | Contents |
|-----------|----------|
| negative addresses | not backed: reserved for the supervisor ([§3.1](03-memory-model.md#31-address-space)) |
| 0 … 19 682 | not backed, so that null pointers trap |
| 19 683 … 19 683 + *S* − 1 | RAM: *S* trytes, starting at `0h1000` (= 19683) |
| above the RAM | not backed |

An access to a non-backed address raises an access fault ([§5.10](05-base-instructions.md#510-exceptions)).

The RAM size *S* MUST be a positive multiple of 3⁹ = 19 683. TVM SHOULD let the user choose it and MUST default to 3¹⁵ = 14 348 907 trytes, so that the default RAM ends just before `0h101000` (= 14368590).

## 9.3 Reset state

When the minimal environment starts a program:

- Every tryte of RAM is 0, except those the program image sets (§9.5).
- `pc` holds the image's entry address. It MUST be a multiple of 3 inside RAM, or the image is rejected.
- `sp` holds the first address above RAM, 19 683 + *S*. This is a multiple of 3, and the stack grows down from it.
- Every other register holds 0.
- The hart is in mode M, and every CSR ([§7.2](07-privileged.md#72-control-and-status-registers)) holds 0.

## 9.4 Environment calls

In the minimal environment, an `ECALL` executed in mode M does not trap and does not stop the machine. TVM performs the service whose number is in `a5`, with arguments in `a0` … `a4`, writes the result to `a0`, and continues at `pc + 3`. No other register or memory changes, except as the service describes.

| `a5` | Service | Arguments | Result in `a0` |
|-----:|---------|-----------|----------------|
| 1 | `exit` | `a0` = status | does not return |
| 2 | `write` | `a0` = descriptor (1 or 2), `a1` = address, `a2` = count | octets written, or an error |
| 3 | `read` | `a0` = descriptor (0), `a1` = address, `a2` = count | octets read (0 at end of input), or an error |

- `exit` stops TVM. The host process exits with status wrapU(`a0`, 8) ([§6.3](06-binary-extension.md#63-conventions)).
- `write` sends the octets in trytes `a1` … `a1 + a2 − 1` to standard output (1) or standard error (2). Every tryte MUST be an octet (0 … 255); otherwise nothing is written and the result is `EINVAL`.
- `read` stores up to `a2` octets from standard input in trytes starting at `a1`.
- Descriptors 0, 1 and 2 are standard input, output and error. They are the only descriptors.

Errors are returned as negative numbers:

| Result | Name | Meaning |
|-------:|------|---------|
| −9 | `EBADF` | the descriptor is not valid for this service |
| −14 | `EFAULT` | the buffer is not entirely inside RAM |
| −22 | `EINVAL` | a negative count, or a tryte that is not an octet |
| −38 | `ENOSYS` | no service has this number |

> **Note.** The error values are those of Linux, so that C code ported later finds familiar numbers.

### Other exceptions

Every other trap, including an `ECALL` from mode U or S, is taken as [§7.7](07-privileged.md#77-taking-a-trap) describes. If the `xtvec` it would use holds 0, TVM instead stops, reports the exception, `pc` and the instruction word ([§5.10](05-base-instructions.md#510-exceptions)) and exits with a non-zero status. `EBREAK` enters TVM's debugger if one is attached and otherwise behaves the same way.

> **Note.** `mtvec` is 0 at reset, so a program that never writes a CSR stops at its first exception, as it did before chapter 7 existed. No device raises an interrupt in the minimal environment; software in M can still raise the S interrupts by writing `mip`.

## 9.5 Program images

A program is loaded from a **TRIUNE image**, a text file that lists the contents of RAM. It is meant to be easy to write and to read by hand. A linker writes the same format when it combines objects ([chapter 12](12-objects-and-linking.md)).

The file is ASCII text, read line by line. A `#` starts a comment that runs to the end of the line. Blank lines are ignored. The lines are:

| Line | Meaning |
|------|---------|
| `TRIUNE-IMAGE 1` | the header; it MUST be the first non-blank, non-comment line |
| `entry` *address* | the initial `pc`; exactly one such line |
| `segment` *address* | the following data starts at *address* |
| `t` *value* … | one tryte per value, at consecutive addresses |
| `w` *value* … | one word per value, 3 trytes each, little-endian ([§3.2](03-memory-model.md#32-multi-tryte-values)) |

Values and addresses use any notation of [§1.4](01-data-types.md#14-textual-notation): decimal, `0t` or `0h`. A loader MUST reject an image that has no header or no `entry`, data before the first `segment`, a tryte value outside ±9 841, data outside RAM, or two segments that write the same tryte.

**Example.** This image prints "Hello, world!" and exits with status 0.

```
TRIUNE-IMAGE 1
entry   0h1000
segment 0h1000
w 0h20AZ1      # ADDI  a5, zero, 2     service: write
w 0h105Z1      # ADDI  a0, zero, 1     descriptor: standard output
w 0h652        # AUIPC a1, 0           a1 <- address of this instruction
w 0h1U66Z1     # ADDI  a1, a1, 21      a1 <- address of the message
w 0h1L07Z1     # ADDI  a2, zero, 14    count: 14 octets
w 0h91         # ECALL
w 0h10AZ1      # ADDI  a5, zero, 1     service: exit
w 0h5Z1        # ADDI  a0, zero, 0     status 0
w 0h91         # ECALL
t 72 101 108 108 111 44 32 119 111 114 108 100 33 10   # "Hello, world!\n"
```

The `AUIPC` sits at 19 689, so the message starts 21 trytes later, at 19 710: just after the 9 instructions (27 trytes) that begin at 19 683.

| Word | Value |
|------|------:|
| `0h20AZ1` (= 1070146) | `ADDI a5, zero, 2` |
| `0h105Z1` (= 535060) | `ADDI a0, zero, 1` |
| `0h652` (= 4511) | `AUIPC a1, 0` |
| `0h1U66Z1` (= 11282707) | `ADDI a1, a1, 21` |
| `0h1L07Z1` (= 7445251) | `ADDI a2, zero, 14` |
| `0h91` (= 244) | `ECALL` |

## 9.6 The full platform

The **full platform** is a machine with 1 to 9 **harts**, numbered from 0, RAM and nine devices: a console, a timer, a power controller, an interrupt controller, a disk, a real-time clock, a screen, a pointer and a network card. At reset every hart runs **firmware** in mode M. The firmware sets up the machine, starts a **kernel** in mode S on hart 0, and then serves it (§9.10). The harts share all physical addresses: each device register, and each word of RAM, is the same for all of them ([§3.4](03-memory-model.md#34-ordering)).

> **Note.** This is the arrangement of RISC-V systems, where firmware such as OpenSBI runs in M and the kernel calls it through the Supervisor Binary Interface. Programs for the minimal environment do not run on the full platform, and the other way around.

## 9.7 Memory map of the full platform

| Physical addresses | Contents |
|--------------------|----------|
| `0hZ000` (= −19683) … −17 497 | network card (§9.8), page −9 |
| `0hZ300` (= −17496) … −15 310 | pointer (§9.8), page −8 |
| `0hZ600` (= −15309) … −13 123 | screen (§9.8), page −7 |
| `0hZ900` (= −13122) … −10 936 | real-time clock (§9.8), page −6 |
| `0hZC00` (= −10935) … −8 749 | disk (§9.8), page −5 |
| `0hM00` (= −8748) … −6 562 | interrupt controller (§9.8), page −4 |
| `0hQ00` (= −6561) … −4 375 | power controller (§9.8), page −3 |
| `0hU00` (= −4374) … −2 188 | timer (§9.8), page −2 |
| `0hX00` (= −2187) … −1 | console (§9.8), page −1 |
| 0 … 19 682 | not backed |
| `0h1000` (= 19683) … 39 365 | RAM: the **firmware region** |
| `0h2000` (= 39366) … 19 683 + *S* − 1 | RAM: the **kernel region** |
| any other address | not backed |

RAM is placed and sized as in §9.2, except that *S* MUST be at least 2 × 3⁹ = 39 366, so that the kernel region is not empty. An access to an address that is not backed raises an access fault.

> **Note.** Each device has its own page ([§8.2](08-virtual-memory.md#82-pages)), so a kernel can map one device into an address space without the others. Devices sit at negative physical addresses and memory at positive ones; the sign split of virtual addresses ([§3.1](03-memory-model.md#31-address-space)) is a separate matter, chosen by the kernel.

## 9.8 Devices

### Registers

- A device register is a **word** at an address that is a multiple of 3.
- A register MUST be accessed with `LW`, `SW`, `LR.W` or `SC.W`. A tryte access, an octet access, an instruction fetch or a page-table read ([§8.6](08-virtual-memory.md#86-translation)) at a device address raises the access fault of that access, as does any address in a device page that holds no register.
- Reading a register has no side effect. Only writes change a device.

### Console

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `TX` | 0 | a value in 0 … 255 sends that octet to the output; any other value is ignored |
| 3 | `RX` | the next input octet, or −1 when input has ended | any value consumes the octet that `RX` shows |
| 6 | `ROWS` | the rows of the terminal that shows the output, or 0 if unknown | ignored |
| 9 | `COLUMNS` | the columns of that terminal, or 0 if unknown | ignored |

The console is interrupt source 1: it is pending while `RX` shows an octet or the end of input. Input that has not arrived yet is not pending. An implementation that cannot tell whether input has arrived without waiting MAY treat it as arrived, and wait when `RX` is read.

`ROWS` and `COLUMNS` MAY change while the machine runs, when the host's terminal changes size. No interrupt marks a change: software reads them again.

> **Note.** A serial port usually consumes a byte when its data register is read. Here a read only looks, and a write to `RX` consumes, so reads never lose input.

### Timer

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `TIME` | the number of ticks since reset | ignored |
| 3 + 3*n*, for *n* = 0 … 8 | `TIMECMP` of hart *n* | the compare value | sets it |

- The M timer interrupt of hart *n* is pending (`mip` trit 4, [§7.6](07-privileged.md#76-interrupts)) exactly when `TIME` ≥ its `TIMECMP`. It stays pending until software writes a larger `TIMECMP`.
- At reset `TIME` is 0 and every `TIMECMP` is 3 812 798 742 493, the largest word. The registers of harts that the machine does not have keep what is written, and do nothing.
- On TVM with one hart, `TIME` advances by 1 for each instruction the hart starts and for each interrupt it takes, unless the real-time mode below is on.
- On TVM with several harts, they take turns in the order of their numbers, over and over. In its turn a hart executes up to 3⁵ = 243 instructions, or up to its `WFI`; one that waits in a `WFI` has no turn until an interrupt is ready. `TIME` advances after each round, by as many ticks as the hart that executed most did, or by 243 if all waited.

> **Note.** Counting instructions instead of host time makes every run repeat exactly, which tests need. `TIME` would take millions of years of instructions to wrap.

`TIME` counts at a **nominal frequency**, the real-time clock's `FREQUENCY`: software takes that many ticks to be one second. On TVM the second is nominal; a host runs it faster or slower.

TVM has a **real-time mode**, off unless the host turns it on. In it, `TIME` follows the host's clock at `FREQUENCY` ticks a second and never goes back, and a `WFI` waits for real until an interrupt is ready, for at most 10 ms.

> **Rationale.** The default makes runs repeat exactly; the real-time mode makes a second last a second for a person at the keyboard, and lets an idle machine leave the host's processor alone. ADR-0046 explains the choice.

### Real-time clock

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `EPOCH` | the seconds from 1970-01-01 00:00:00 UTC to reset | ignored |
| 3 | `FREQUENCY` | the nominal ticks of `TIME` in a second | ignored |

- The time is `EPOCH` + ⌊`TIME` / `FREQUENCY`⌋ seconds since 1970-01-01 00:00:00 UTC, leap seconds not counted.
- `FREQUENCY` MUST be at least 1 and at most 1 000 000, and MUST divide 10⁹, so that a tick is a whole number of nanoseconds.
- On TVM, `FREQUENCY` is 1 000 000. `EPOCH` is the host's time when the `tvm` command starts the machine, or the value of its option `--epoch`; a machine that a program builds with TVM's library starts at 0 unless that program sets it, so that runs repeat exactly.
- The clock raises no interrupt.

> **Rationale.** A clock that is read once and then advanced by `TIME` keeps the timer as the only source of change in the machine. ADR-0044 explains the choice.

### Power controller

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `EXIT` | 0 | stops the machine; TVM exits with status wrapU(value, 8) ([§6.3](06-binary-extension.md#63-conventions)) |

### Interrupt controller

A **source** is a device condition that can interrupt. Source *n*, for *n* = 1 … 26, is trit *n* of the controller's registers; trit 0 is never a source.

| *n* | Source | Pending while |
|----:|--------|---------------|
| 1 | console input | `RX` shows an octet or the end of input |
| 2 | disk | `STATUS` is not 0 |
| 3 | pointer | `KIND` is not 0 |
| 4 | screen | `STATUS` is not 0 |
| 5 | network card | `RECEIVED` is not 0 |

Sources are **level-triggered**: a source is pending exactly while its condition holds. Software clears it by changing the device, not the controller.

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `PENDING` | trit *n* is 1 when source *n* is pending, else 0 | ignored |
| 3 | `ENABLE` | trit *n* is 1 when source *n* is enabled, else 0 | trit *n* becomes 1 if the written trit *n* is 1 and *n* is a source, else 0 |
| 6 | `HARTS` | how many harts the machine has | ignored |
| 9 + 3*n*, for *n* = 0 … 8 | `CALL` of hart *n* | 1 while the hart is called, else 0 | 1 calls it; any other value ends the call |

- The controller holds the S external interrupt (`mip` trit 5, [§7.6](07-privileged.md#76-interrupts)) of hart 0 at 1 while some source is both pending and enabled. The sources do not interrupt the other harts.
- The M software interrupt (`mip` trit 2) of hart *n* is pending exactly while its `CALL` is 1.
- The platform never sets the M external interrupt (`mip` trit 6).
- At reset `ENABLE` and every `CALL` are 0.

For example, writing 12 = `0t110` to `ENABLE` enables sources 1 and 2.

> **Rationale.** With level-triggered sources that go to one hart, a kernel learns what to service with one `LW` of `PENDING`. A RISC-V PLIC adds priorities and a claim register, and claiming is a read with a side effect, which this section forbids. [ADR-0112](../docs/adr/0112-harts-that-take-turns.md) explains the harts.

### Disk

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `BLOCK` | the block number | sets it |
| 3 | `ADDRESS` | the physical address of the buffer | sets it |
| 6 | `COMMAND` | 0 | 1 reads block `BLOCK` into RAM at `ADDRESS`; −1 writes RAM at `ADDRESS` to block `BLOCK`; any other value is ignored |
| 9 | `STATUS` | 0 idle, 1 done, −1 failed | any value sets it to 0 |
| 12 | `COUNT` | the number of blocks | ignored |

- A **block** is 3⁷ = 2187 trytes, the size of a page ([§8.2](08-virtual-memory.md#82-pages)). The blocks are numbered 0 … `COUNT` − 1.
- A command is accepted only while `STATUS` is 0 and no transfer goes on. Otherwise it is ignored.
- An accepted command uses the `BLOCK` and the `ADDRESS` of its moment. Writing a register later does not change or stop its transfer.
- An accepted command **fails** if `BLOCK` is not in 0 … `COUNT` − 1, if `ADDRESS` is not a multiple of 2187, or if the 2187 trytes from `ADDRESS` are not all RAM. A failed command sets `STATUS` to −1 and changes no memory and no block.
- Otherwise the disk moves the whole block, then sets `STATUS` to 1. It reads and writes physical memory: no translation ([chapter 8](08-virtual-memory.md)) and no permission check applies.
- The transfer MAY finish at any time after the command. Software MUST wait for `STATUS` to change, by reading it or by taking the interrupt of source 2. Until then it MUST NOT write to the page at `ADDRESS`, nor rely on what a page that is being read holds.
- On TVM a transfer finishes a number of ticks of the timer after the command, which `--disk-latency` gives. The default is 0: before the next instruction starts.
- A transfer into RAM ends the hart's reservation ([§8.11](08-virtual-memory.md#811-atomic-access)).
- At reset `BLOCK`, `ADDRESS` and `STATUS` are 0. A platform without a disk shows `COUNT` = 0, so every command fails.

> **Note.** This is direct memory access (DMA): one command moves a whole page while the hart goes on. Because a block is a page, a kernel's block cache can hand a cached block to an address space without copying it.

### Disk images

TVM keeps the disk in a host file. Each tryte of a block takes 2 octets: a little-endian two's-complement integer in −9841 … 9841. Block *b* starts at octet 4374*b*, and 4374 = `0h600`. The file's length MUST be a multiple of 4374. A block that holds an integer outside the range of a tryte cannot be read: the command fails. A write reaches the file before `STATUS` becomes 1; if the machine stops first, the block MAY hold its old contents, or a part of each.

> **Note.** A file of zero octets of the right length is a disk whose trytes are all 0. TVM takes the disk with `--disk FILE`.

### Screen

The screen shows a picture kept in RAM, the **framebuffer**. It has a **blitter**, which draws into RAM by commands, and a **cursor**, which it shows over the picture.

A **pixel** is a tryte:

- Trits t6–t8 are red, t3–t5 green and t0–t2 blue. Each channel is a balanced number in −13 … 13: −13 is none of that color, 13 is all of it.
- A pixel with channels *r*, *g* and *b* is 729*r* + 27*g* + *b*. White is 9841 = `0t111111111`, black is −9841, and 0 is the gray in the middle.
- A host shows a channel *c* at (*c* + 13) / 26 of its brightest.

> **Note.** Three trits a channel give 27 levels and 19 683 colors, about as many as 14 bits. Inverting a color is negating its tryte.

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `WIDTH` | the pixels in a row | ignored |
| 3 | `HEIGHT` | the rows | ignored |
| 6 | `BASE` | the physical address of the framebuffer | sets it |
| 9 | `LIST` | the physical address of a list of commands | sets it |
| 12 | `COMMAND` | 0 | 1 runs the list at `LIST`; any other value is ignored |
| 15 | `STATUS` | 0 idle, 1 done, −1 failed | any value sets it to 0 |
| 18 | `CURSOR_X` | the column of the cursor's corner | sets it |
| 21 | `CURSOR_Y` | the row of the cursor's corner | sets it |
| 24 | `CURSOR` | the physical address of the cursor's mask, or 0 | sets it |

- The framebuffer is the `WIDTH` × `HEIGHT` trytes from `BASE`, row by row: pixel (*x*, *y*) is at `BASE` + *y* × `WIDTH` + *x*. If they are not all RAM, the screen shows black.
- The screen shows what the framebuffer holds, whether the hart or the blitter wrote it. How soon a change appears is up to the implementation.
- On TVM `WIDTH` is 1024 = `0t111T0T1` and `HEIGHT` is 768 = `0t1001110` ([ADR-0061](../docs/adr/0061-a-larger-screen.md)).
- At reset `BASE`, `LIST`, `STATUS`, `CURSOR_X`, `CURSOR_Y` and `CURSOR` are 0.

#### Masks

A **mask** of *w* × *h* pixels is *w* × *h* trits from an address *a*, row by row, nine to a tryte: pixel *i* = *y* × *w* + *x* is trit *i* mod 9 of the tryte at *a* + ⌊*i* / 9⌋.

#### The cursor

- The cursor is a mask of 16 × 16 pixels at `CURSOR`: 256 trits in 29 trytes. Its pixel (0, 0) is at column `CURSOR_X` and row `CURSOR_Y` of the screen.
- A trit 1 shows white, −1 shows black, and 0 shows the picture.
- The cursor is not written to the framebuffer. Parts of it outside the screen are not shown. If `CURSOR` is 0, or its 29 trytes are not all RAM, no cursor is shown.

> **Note.** A pointer's shape has exactly three kinds of pixel, one trit's worth: white, black and clear. Moving the cursor writes two registers and redraws nothing.

#### The blitter

A **surface** is a rectangle of pixels in RAM, given by an address *a*, a stride *s*, a width *w* and a height *h*: pixel (*x*, *y*) is at *a* + *y* × *s* + *x*. The blitter keeps two: the **target**, which commands draw into, and the **source**, which `COPY` reads. At the start of each list both are the screen: `BASE`, `WIDTH`, `WIDTH`, `HEIGHT`.

A **list** is a sequence of words from `LIST`. Each command is an operation word followed by its arguments, one word each.

| Operation | Command | Arguments | Does |
|----------:|---------|-----------|------|
| 0 | `END` | | ends the list |
| 1 | `TARGET` | *a*, *s*, *w*, *h* | sets the target |
| 2 | `SOURCE` | *a*, *s*, *w*, *h* | sets the source |
| 3 | `FILL` | *x*, *y*, *w*, *h*, *color*, *weight* | fills a rectangle of the target with *color* |
| 4 | `COPY` | *sx*, *sy*, *w*, *h*, *x*, *y*, *weight* | copies the rectangle at (*sx*, *sy*) of the source to (*x*, *y*) of the target |
| 5 | `GLYPH` | *a*, *w*, *h*, *x*, *y*, *fg*, *bg* | draws the mask at *a* at (*x*, *y*): a trit 1 as *fg*, −1 as *bg*; 0 leaves the target |

- A rectangle at (*x*, *y*) of *w* × *h* covers the columns *x* … *x* + *w* − 1 and the rows *y* … *y* + *h* − 1. Only its pixels inside the target are drawn and, for `COPY`, only those whose source pixel is inside the source. A rectangle with *w* ≤ 0 or *h* ≤ 0 draws nothing.
- **Weight.** For a *weight* *k* in 0 … 27, each channel of a drawn pixel becomes (*k* × *new* + (27 − *k*) × *old*) / 27, rounded to the nearest integer, where *new* is the channel of the color drawn and *old* that of the target's pixel. A weight of 27 replaces the pixel, and 0 leaves it.
- `COPY` reads every pixel it copies before it writes one, so the two rectangles may overlap.
- A command is accepted only while `STATUS` is 0. The list then runs to its `END` and sets `STATUS` to 1.
- A list **fails**, and sets `STATUS` to −1, at the first of these:
  - a word of the list that is not RAM, or a `LIST` that is not a multiple of 3;
  - an operation that is not in the table;
  - a `TARGET` or `SOURCE` with *w* or *h* negative, or *s* less than *w*;
  - a *weight* outside 0 … 27;
  - a command that draws at least one pixel, when its target, its source or its mask is not all RAM. A surface's trytes are those from *a* to *a* + (*h* − 1) × *s* + *w* − 1.

  The commands before the one that fails have drawn.
- The blitter reads and writes physical memory, with no translation and no permission check. Writing RAM ends the hart's reservation ([§8.11](08-virtual-memory.md#811-atomic-access)).
- A list MAY finish at any time after the command. Software MUST wait for `STATUS` to change, as for the disk. On TVM it finishes before the next instruction starts.

> **Rationale.** Rounding to the nearest integer never meets a tie, because 27 is odd. In balanced ternary it is what dropping three trits does. The blitter runs as fast as the host, not as fast as the emulated hart: on TVM a loop over the 307 200 pixels of the screen would take a large part of a second. ADR-0055 explains the choices.

### Pointer

The pointer reports a mouse over the screen as a queue of **events**. Its registers show the oldest event.

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `KIND` | 0 no event, 1 move, 2 press, 3 release, 4 wheel | ignored |
| 3 | `X` | the column of the pointer | ignored |
| 6 | `Y` | the row of the pointer | ignored |
| 9 | `BUTTON` | for a press or a release, the button: 1 left, 2 middle, 3 right; for the wheel, 1 away from the user and −1 toward; else 0 | ignored |
| 12 | `BUTTONS` | trit *n* − 1 is 1 while button *n* is held, after the event | ignored |
| 15 | `NEXT` | 0 | any value consumes the event |

- `X` is in 0 … `WIDTH` − 1 and `Y` in 0 … `HEIGHT` − 1 of the screen.
- When the queue is empty, every register reads 0.
- An implementation MAY drop or merge moves when its queue is full, but MUST keep presses, releases and wheel events, in order. TVM keeps 243 events.
- The pointer is interrupt source 3: it is pending while `KIND` is not 0.
- A platform with no mouse attached shows no events.

> **Note.** The platform has no keyboard device of its own. A host that shows the screen in a window sends the keys typed there to the console's input, as a terminal would, so programs read keys as they do now.

### Network card

The network card sends **frames** to the cards of other machines on the same cable, and receives theirs. A frame is one of Ethernet: 14 to 1514 octets, which begin with the address of the receiver (6 octets), the address of the sender (6) and the type of what follows (2). It takes a tryte of RAM for each octet.

| Offset | Register | Read | Write |
|-------:|----------|------|-------|
| 0 | `STATION` | the number of the card, in 0 … 16 777 215 | ignored |
| 3 | `LINK` | 1 with a cable, else 0 | ignored |
| 6 | `SEND_ADDRESS` | the physical address of the frame to send | sets it |
| 9 | `SEND` | 0 | *n* sends the *n* octets at `SEND_ADDRESS` as a frame |
| 12 | `RECEIVE_ADDRESS` | the physical address for the next frame | sets it |
| 15 | `RECEIVED` | the length of the oldest frame that waits, or 0 | 1 moves that frame to `RECEIVE_ADDRESS`; −1 drops it; any other value is ignored |

- The address of the card is 02-54-52 and then the three octets of `STATION`, the most significant first. Cards on one cable MUST have different numbers. A platform without a cable shows `LINK` = 0 and never receives.
- `SEND` takes a copy of the frame before the next instruction of the hart starts, so software can use its memory again at once. It sends nothing, and reports nothing, if there is no cable, if *n* is not in 14 … 1514, if the *n* trytes are not all RAM, or if one of them is not in 0 … 255.
- The card gives software every frame that comes, whoever it is for. Software MUST compare the first six octets with its own address.
- Moving a frame to RAM is complete before the next instruction starts, and ends the hart's reservation ([§8.11](08-virtual-memory.md#811-atomic-access)). If the trytes at `RECEIVE_ADDRESS` are not all RAM, the frame is dropped.
- Frames MAY be lost, come twice or come in another order. The card MAY lose those that come while many wait. TVM keeps 81.
- The network card is interrupt source 5: it is pending while `RECEIVED` is not 0.

> **Rationale.** Real cards share rings of descriptors with software, which lets many frames be under way. Two registers for each direction show the same things, DMA, interrupts and frames that get lost, and need no protocol of their own. [ADR-0116](../docs/adr/0116-network-card-and-cable.md) says why the frames are those of Ethernet.

> **Note.** With `tvm --cable DIR` or `tos run --cable DIR`, TVM joins the machines that name the same folder, on one host and without its network. The first gets `STATION` 1, the next 2, and so on.

## 9.9 Reset and loading

TVM loads two images ([§9.5](#95-program-images)) and MAY attach a disk image (§9.8): the **firmware**, which MUST lie entirely in the firmware region, and optionally a **kernel**, which MUST lie entirely in the kernel region. Each image's entry MUST be a multiple of 3 inside its own region.

At reset:

- Every tryte of RAM is 0, except those the images set.
- Every hart is in mode M, and every CSR holds 0, except `mhartid`, which holds the hart's number.
- `pc` holds the firmware's entry.
- `a0` holds the hart's number; `a1` the kernel's entry, or 0 without a kernel; `a2` the first address above RAM, 19 683 + *S*. Every other register holds 0.
- The devices are as §9.8 describes.

Nothing services an `ECALL` on the full platform: it is an ordinary trap. As in §9.4, if a trap would go to an `xtvec` that holds 0, TVM stops and reports it.

## 9.10 Firmware

The firmware is the software that runs in mode M. The repository holds one, written in TAS ([firmware/](../firmware/README.md)); any firmware that meets this section can replace it.

### Starting the kernel

The firmware MUST start the kernel at its entry address, in mode S, on hart 0. The other harts wait until the kernel starts them with `start_hart`. Each hart starts with:

| State | Value |
|-------|-------|
| `satp`, `sstatus`, `sie` | 0 |
| `a0` | the hart's number |
| `a1` | on hart 0, 39 366, the first address of the kernel region; on another, the value given to `start_hart` |
| `a2` | the first address above RAM |
| `medeleg` | trits 1 to 9 and 12 to 16: every exception except an `ECALL` from S, so the value `0h4D1DDC` (= 64333884) |
| `mideleg` | trits 1, 3 and 5, the S interrupts: 273 |

The other registers are not defined.

### Services

The kernel calls the firmware with an `ECALL` from S. The service number is in `a5` and the arguments in `a0` … `a4`. The firmware writes the result to `a0`, changes no other register, and returns to the instruction after the `ECALL`.

| `a5` | Service | Arguments | Result in `a0` |
|-----:|---------|-----------|----------------|
| 1 | `exit` | `a0` = status | does not return: writes `a0` to `EXIT` |
| 4 | `putchar` | `a0` = octet | 0; or `EINVAL` (−22) if `a0` is not in 0 … 255 |
| 5 | `getchar` | | the next input octet, which it consumes, or −1 when input has ended |
| 6 | `set_timer` | `a0` = a value of `TIME` | 0 |
| 7 | `time` | | the value of `TIME` |
| 8 | `harts` | | how many harts the machine has |
| 9 | `start_hart` | `a0` = hart, `a1` = address, `a2` = value | 0, and the hart starts at the address in mode S; or `EINVAL` if there is no such hart, it has started, or the address is 0 |
| 10 | `call_hart` | `a0` = hart | 0, and the S software interrupt of the hart (`mip` trit 1) becomes pending; or `EINVAL` if there is no such hart or it has not started |
| 11 | `fence` | | 0, after every hart that has started has executed `SFENCE.VMA zero` since the call |

Any other number returns `ENOSYS` (−38).

- `exit` has the number and meaning of the minimal environment's `exit` (§9.4), so a kernel's exit code works in both.
- `set_timer` is for the hart that calls it, as every other service is. It clears the S timer interrupt (`mip` trit 3). When `TIME` reaches `a0`, the S timer interrupt becomes pending; the kernel takes it if it has enabled it in `sie` ([§7.6](07-privileged.md#76-interrupts)).

- The hart that is called clears its S software interrupt itself: S may write `sip` trit 1.
- `fence` returns even if other harts have their S interrupts off, or call `fence` at the same time.

> **Note.** The firmware implements `call_hart` and `fence` with `CALL`: an M interrupt is always taken in a less privileged mode. A kernel uses `fence` after it changes page tables that another hart may use ([§8.10](08-virtual-memory.md#810-sfencevma)).

> **Note.** S cannot write `mip` trit 3, so it cannot clear a timer interrupt itself: it calls `set_timer` again, with the next deadline or with the largest word. The firmware implements the service with the M timer: it writes `TIMECMP` and enables the M timer interrupt; when that interrupt arrives, it sets `mip` trit 3 and disables the M timer interrupt until the next `set_timer`.

### Other traps

A trap that reaches the firmware and is none of the above, such as an exception in the firmware itself, is an error. The firmware SHOULD report it on the console and stop the machine with status 70.

## 9.11 Open questions

- Whether the minimal environment needs more services (time, command-line arguments) for the conformance tests.
- Physical memory protection, so that the firmware region cannot be written from S.
- A way to pass the kernel arguments or a description of the machine.
