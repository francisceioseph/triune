# ADR-0047: Give the console a line discipline that follows `termios`, with Linux's layout and numbers

- **Status:** Proposed
- **Date:** 2026-12-12
- **Affects:** [os/interface.md](../../os/interface.md) §2 and §3, the kernel's console, the C library, `System`, `sh`, the new utility `stty`, `tos run`

## Context

The console's line discipline in Triune OS was fixed. It always gathered a line before a read could return, and it always echoed. A full-screen program cannot work that way:
- an editor needs each key as it is typed, unechoed;
- a game needs to read with a timeout;
- a password prompt needs input without echo.

POSIX gives programs this control through `termios` ([ADR-0003](0003-posix-and-binary-interop.md)). Triune OS follows Linux's numbers for its calls, so a program ported from Linux expects Linux's `struct termios` and `ioctl` requests.

[ADR-0046](0046-console-size-and-real-time.md) already gave the console a window size. This ADR covers the modes.

## Decision

### 1. The structure and the requests

- **`struct termios`.** It is Linux's kernel structure, 36 octets:
  - four flag words of 4 octets: `c_iflag`, `c_oflag`, `c_cflag` and `c_lflag`;
  - `c_line`;
  - `c_cc[19]`.
  The C library uses the same layout, with no speed fields.
- **`ioctl` on the console** gains Linux's requests:

  | Request | Number | Does |
  |---------|-------:|------|
  | `TCGETS` | 0x5401 | writes the structure |
  | `TCSETS` | 0x5402 | sets it |
  | `TCSETSW` | 0x5403 | sets it; output is synchronous, so there is nothing to drain |
  | `TCSETSF` | 0x5404 | sets it and drops unread input |
  | `TCFLSH` | 0x540B | drops unread input, for an argument of 0 or 2 |

- **Defaults.** At boot the modes are Linux's: canonical, echoing, signals on, a carriage return read as a new line, and the usual characters.

### 2. What the modes do

The flags that act:

| Flag | Effect |
|------|--------|
| `ICRNL` | a carriage return arrives as a new line |
| `ISIG` | `VINTR` and `VQUIT` signal the foreground group, as Ctrl-C and Ctrl-\\ did ([ADR-0045](0045-signals-and-process-groups.md)) |
| `ICANON` | line editing with `VERASE` (and backspace 8), `VKILL` and `VEOF`; a read returns at most one line |
| `ECHO` | input is echoed, as before: when a program reads it |

- **Noncanonical mode.** A read follows `VMIN` and `VTIME`, as POSIX describes. The table is in [os/interface.md §3](../../os/interface.md#the-console).
  - A timeout counts in tenths of a second of the nominal clock.
  - The console wakes a waiting reader at each timer interrupt, every 20 ms.
- **Changing modes.** Leaving canonical mode makes a partly typed line readable at once.
- **Kept but inert.** Every other flag is kept, so that `TCGETS` returns what `TCSETS` set, and changes nothing. That includes `OPOST` and `ONLCR`: the kernel never changes output, and the host's terminal starts a new line on `\n`.
- **Disabled characters.** A character of 0 in `c_cc` is disabled, as `_POSIX_VDISABLE` is on Linux.

### 3. The C library, `System` and the utilities

- **The C library:**
  - `<termios.h>` with `tcgetattr`, `tcsetattr` (`TCSANOW`, `TCSADRAIN`, `TCSAFLUSH`), `tcflush`, `cfmakeraw`, and `cfgetispeed` and `cfgetospeed`, which always give `B38400`;
  - `isatty` asks `TCGETS`, so it is true only for the console.
- **`System`** gains `TOTerminal`:
  - `isTerminal`, `rows` and `columns`;
  - `makeRaw(signals:)`, `waitFor(octets:tenths:)`, `save` and `restore`.
- **`stty`** is a new utility:
  - `stty` and `stty -a` show the size, the characters and the flags;
  - `stty size`;
  - and the settings `raw`, `-raw`, `cooked`, `sane`, `[-]FLAG`, `rows N`, `cols N`, `min N`, `time N`, and `intr`, `quit`, `erase`, `kill` and `eof`.
- **`sh`** saves the terminal's modes after each foreground job:
  - after a job that a signal killed, it brings back the modes from before the job, since a program killed in raw mode cannot restore them;
  - after any other job, it keeps the new modes, so `stty -echo` lasts.
- **`tos run`** also turns off the host's `icrnl`, `ixon` and `iexten`, so Ctrl-S, Ctrl-Q, Ctrl-V and a carriage return reach Triune OS as typed. The host's output processing stays on.

## Alternatives considered

### A private `ioctl` that switches between cooked and raw

It is less code. But it is not POSIX, `stty` could not show anything, and every ported program would need changes.

### Process output too (`OPOST`, `ONLCR`)

Triune OS would turn `\n` into `\r\n` itself, and `tos run` would set the host to `-opost`. But every test transcript would gain carriage returns, and the host's terminal already does this well. The flags are kept so a program that sets and reads them sees what it set.

### Signals that interrupt a read with a timeout through their own timer

The console could arm a timer for each waiting reader. Waking the reader at each timer interrupt and comparing with a deadline reuses what `nanosleep` does ([ADR-0044](0044-clock-and-time.md)), at a precision of 20 ms, finer than `VTIME`'s tenth of a second.

## Consequences

- Programs can read keys one at a time, with or without a timeout, and without echo: the base of the editor, the pager and the game of M11.
- Linux's numbers mean C code that uses `termios` compiles and runs unchanged, within the flags that act.
- `OPOST` and `ONLCR` are accepted but do nothing. A program that turns `OPOST` off and expects a bare line feed still gets a new line from the host. Full-screen programs move the cursor explicitly, so this matters little.
- A program killed in raw mode no longer leaves the shell unusable. But a program that ends normally without restoring the modes does leave them changed, as on Linux, until `stty sane`.
