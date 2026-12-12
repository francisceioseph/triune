# ADR-0046: Show the terminal's size in two console registers, and let TVM follow the host's clock in a real-time mode

- **Status:** Proposed
- **Date:** 2026-12-12
- **Affects:** [spec §9.8](../../spec/09-platform.md#98-devices), TVM, `tos run`, [os/interface.md](../../os/interface.md) §2 and §3, the C library

## Context

Milestone M11 gives Triune OS a terminal that full-screen programs can use: an editor, a pager, a game. Two things are missing below the kernel.

- **The size of the screen.** The console of [spec §9.8](../../spec/09-platform.md#console) is a stream of octets. A program that draws a screen needs its rows and columns, and needs to know when the user resizes the window.
- **Time that matches the user's.** On TVM, `TIME` counts instructions, and [ADR-0044](0044-clock-and-time.md) made 10⁶ of them a nominal second. That keeps every run exactly the same, which tests need. But a person at the keyboard sees `sleep 1` last as long as a million instructions take on the host, and an animation runs at the speed of the emulator. Also, a machine that waits for a key runs its idle loop at full speed, and keeps a host core busy.

## Decision

### 1. `ROWS` and `COLUMNS`

- The console gains two read-only registers:

  | Offset | Register | Read |
  |-------:|----------|------|
  | 6 | `ROWS` | the rows of the terminal, or 0 if unknown |
  | 9 | `COLUMNS` | the columns of the terminal, or 0 if unknown |

- The values may change while the machine runs. No interrupt marks a change: software reads the registers again.
- TVM asks the host's terminal with `stty size` on `/dev/tty` when the machine starts, then twice a second. Without a terminal, both registers stay 0.

### 2. The window size in Triune OS

- The kernel reads `ROWS` and `COLUMNS` at boot and at each timer interrupt, every 20 ms nominal. A value of 0 gives 24 rows or 80 columns.
- When they change, the console takes the new size and sends `SIGWINCH` to the foreground group. The default action of `SIGWINCH` already does nothing ([ADR-0045](0045-signals-and-process-groups.md)).
- `ioctl` on the console gains two requests, with Linux's numbers:

  | Request | Number | Does |
  |---------|-------:|------|
  | `TIOCGWINSZ` | 21523 (0x5413) | writes a `struct winsize` |
  | `TIOCSWINSZ` | 21524 (0x5414) | sets the rows and columns, until the host's terminal changes size; sends `SIGWINCH` to the foreground group if they change |

- `struct winsize` is 8 octets: four `unsigned short`s, `ws_row`, `ws_col`, `ws_xpixel` and `ws_ypixel`. The pixel sizes are always 0.
- The C library gains `<sys/ioctl.h>` with `ioctl(fd, request, arg)`, which takes one pointer argument.

### 3. A real-time mode in TVM

- `System::set_realtime(true)`, and the `tvm` option `--realtime`, turn the mode on. `tos run` turns it on by default; its option `--no-realtime` turns it off.
- In real-time mode:
  - `TIME` follows the host's clock at `FREQUENCY` ticks a second, from the moment the mode was turned on. It never goes back, and TVM reads the host's clock every 256 instructions.
  - After a `WFI`, TVM sleeps until the timer or a source of the interrupt controller is pending, for at most 10 ms. The cap means a machine that waits with every interrupt disabled still runs.
- Spec §9.8 states the default, where each instruction is a tick, and describes the real-time mode.
- The mode is off by default: tests, `tvm` without the option, and every `System` a program builds keep repeating exactly.

### 4. Output while the machine waits

The console flushes its output when software checks for input and none has arrived. A prompt or a screen that does not end in a new line then shows at once, in both modes.

## Alternatives considered

### A fixed 80 by 24, changed with `stty`

This needs no new registers. But a full-screen program would not fill a larger window or follow a resize. A `stty rows` by hand is a poor substitute for what every terminal tells its programs.

### An interrupt when the size changes

A new interrupt source would tell the kernel at once. But the kernel already wakes every 20 ms, and a resize that shows 20 ms later is not noticed. Reading two registers on the timer's interrupt keeps the interrupt controller unchanged.

### `TIME` from the host's clock, always

This is simplest for people, but two runs of one program would differ, and the boot tests could no longer check `date`, `sleep` or a game's score. The mode keeps both: exact runs for tests, real seconds for people.

### Leave time as it is

`sleep 1` would last a nominal second, between a third of a second and a few seconds of real time, depending on the host and the build. A game or the timeout of the Escape key would run at an unpredictable speed, and an idle machine would keep a host core busy.

## Consequences

- Full-screen programs can fill the terminal and redraw on `SIGWINCH`.
- In `tos run`, `sleep 1` lasts one second, and an idle Triune OS uses almost no host CPU.
- A run in real-time mode does not repeat exactly. Tests must leave it off, and a bug seen in `tos run` may need `--no-realtime` to reproduce.
- TVM runs `stty` on the host to learn the size. Where there is no `stty` or no `/dev/tty`, the size is unknown and the kernel uses 24 by 80.
