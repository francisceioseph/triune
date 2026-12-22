# ADR-0044: Add a real-time clock to the full platform, give `TIME` a nominal frequency, and keep the time of each file's last change

- **Status:** Accepted; the inode format superseded by [ADR-0085](0085-names-links-and-times.md), which adds the other two times
- **Date:** 2026-12-12
- **Affects:** [spec §9.6–9.8 and §9.11](../../spec/09-platform.md#98-devices), TVM, [os/interface.md](../../os/interface.md) §2 and §5, the file system of [ADR-0029](0029-triune-os-file-system.md), the C library, `System`, `ls`, `touch`

## Context

Milestone M10 moves Triune OS toward POSIX ([ADR-0003](0003-posix-and-binary-interop.md)). The full platform's only clock is the timer's `TIME`, and on TVM it counts instructions:

- nothing tells software what day it is;
- nothing says how many ticks make a second, so `sleep` cannot be written;
- files carry no times, so `ls -l` and `touch` cannot show or change one.

[Spec §9.11](../../spec/09-platform.md#911-open-questions) listed "a timer that counts real time, and a way for the firmware to tell the kernel its frequency" as open.

Tests need every run to repeat exactly. That is why `TIME` counts instructions, and it rules out reading the host's clock while the machine runs.

## Decision

### 1. A real-time clock

- The full platform gains a sixth device, the **real-time clock**, in page −6 at `0hZ900` (= −13122). It has two read-only registers:
  - `EPOCH`: the seconds from 1970-01-01 00:00:00 UTC to reset;
  - `FREQUENCY`: the nominal ticks of `TIME` in a second.
- The time is `EPOCH` + ⌊`TIME` / `FREQUENCY`⌋.
- `FREQUENCY` is at most 10⁶ and divides 10⁹, so a tick is a whole number of nanoseconds and the arithmetic fits a word.
- On TVM:
  - `FREQUENCY` is 10⁶: one instruction is a nominal microsecond.
  - `EPOCH` is the host's time when the `tvm` command starts. The option `--epoch` overrides it.
  - A `System` that a program builds starts at 0 unless the program calls `set_epoch`, so that tests repeat.

### 2. Clock calls

| `a5` | Call | Does |
|-----:|------|------|
| 113 | `clock_gettime` | `CLOCK_REALTIME`, from the clock, and `CLOCK_MONOTONIC`, from reset |
| 101 | `nanosleep` | waits at least the time asked |
| 88 | `utimensat` | sets a file's time of last change, with `UTIME_NOW` and `UTIME_OMIT` |

- A sleeping process wakes at the timer's interrupts, every 20 000 ticks (20 ms nominal). So a sleep lasts what was asked, rounded up to the next tick of the scheduler.
- `nanosleep` does not write `rem`, because until signals can interrupt it (M10e) it always sleeps the whole time.

### 3. The time of a file

- An inode gains a 19th word, `mtime`: the seconds since 1970 of the last change. So an inode is 57 trytes, and a block holds 38 of them.
- The superblock's magic becomes the trytes 84, 70, 50 (`TF2`, 19 372 402 344), so a kernel refuses a disk of the old format instead of misreading it.
- These set `mtime` to now:
  - creating an inode;
  - a write that changes data, and so also a change to a directory's entries;
  - truncation.
- `struct stat` grows to 40 octets with `st_mtime` (octets 32–39), and `mkfs` gives every file of an image one time, 0 unless set. `tos` stamps the system disk it writes with the host's time.
- Only one time is kept. POSIX's time of last access and of last status change are left out: keeping an access time costs a disk write on every read.

### 4. The C library and the utilities

- `<time.h>` gains:
  - `time`, `clock_gettime` and `nanosleep`;
  - `gmtime`, `gmtime_r` and `timegm`, computed with Howard Hinnant's algorithm for the civil calendar;
  - `strftime`, with the conversions of [os/posix.md](../../os/posix.md).
- `<unistd.h>` gains `sleep`, and `<sys/stat.h>` gains `utimensat`.
- There are no time zones: every calendar time is UTC.
- `System` gains `TODate`: `now()`, `init(seconds:)`, `formatted(_:)` and `sleep(_:)`. It also gains `TOFileStatus.modified` and `TOFile.touch(_:)`.
- New utilities:
  - `date [-r SECONDS] [+FORMAT]`;
  - `sleep SECONDS`.
- Changed utilities:
  - `touch` now sets the time of files that exist;
  - `ls -l` shows the day of each file's last change, as `YYYY-MM-DD`.

## Alternatives considered

### A clock read from the host at every access

A register that gave the host's time at each read would be simpler to state, but two runs of one program would differ, and the boot tests could not check `date` or `ls -l`.

### Only a nominal frequency, with a fixed epoch

Without `EPOCH`, every machine would start on the same day, and `date` would never show the real one. The register costs one page and keeps the choice to the host, or to the test.

### All three times of POSIX

`atime` and `ctime` would need two more words per inode and a write per read. They can come later in a new format, which the magic number makes safe.

## Consequences

- `sleep`, `date`, `touch` and `ls -l` behave as their POSIX forms do, in UTC.
- Old disk images no longer boot: `tos` rebuilds them, and the kernel says that the disk holds no Triune file system.
- `ls -l` prints one more column, so the boot tests' expected text changed there.
- A sleep wakes on the scheduler's ticks; a finer timer could come with signals or later.
- The nominal second of TVM runs faster than a real one on a fast host. That is the price of runs that repeat.
