# Triune OS

**Status:** Draft. Decided in [ADR-0028](../docs/adr/0028-triune-os-kernel.md) (kernel and system interface) and [ADR-0029](../docs/adr/0029-triune-os-file-system.md) (file system).

A small Unix-like operating system for TRIUNE, written in Tri-C: a monolithic kernel in the style of xv6, with a file system in the style of MINIX and Unix v6, a C library, a shell and core utilities. It runs on TVM's full platform ([spec §9.6](../spec/09-platform.md#96-the-full-platform)), started by the [firmware](../firmware/README.md).

| Path | Contents |
|------|----------|
| [interface.md](interface.md) | the system interface: programs, system calls, files, errors, structures (normative) |
| [posix.md](posix.md) | what Triune OS covers of POSIX |
| [sh.md](sh.md) | the language of the shell |
| [tui.md](tui.md) | the library of full-screen programs |
| [kernel/](kernel/) | the kernel |
| [user/lib/](user/lib/), [user/include/](user/include/) | the C library and its headers |
| [user/lib/to/](user/lib/to/) | library modules of [Triune Objective-C](../tobjc/README.md), which programs import: `System`, the system layer ([ADR-0036](../docs/adr/0036-tobjc-system-layer.md)), `TUI`, for full-screen programs ([tui.md](tui.md)), and `Shapes` |
| [user/apps/](user/apps/) | the programs of the desktop, in `/apps`: a folder `NAME.app` for each ([ADR-0099](../docs/adr/0099-window-server.md), [ADR-0106](../docs/adr/0106-programs-as-bundles-and-preferences.md)) |
| [user/bin/](user/bin/) | the programs: `init` in Tri-C, `sh` and the utilities in Triune Objective-C, the demos `zoo` and `shapes` ([below](#the-programs)) |
| [ports/](ports/README.md) | programs written for other systems, such as zForth and kilo |
| [root/](root/) | files copied to the system disk, such as `/etc/motd` and the script `/etc/demo.sh` |
| [src/](src/) | `tos`, the Rust crate that builds all of it, and `mkfs` |
| [tests/boot.rs](tests/boot.rs) | tests that boot the system and use it through the shell |
| [tests/sh.rs](tests/sh.rs), [tests/ports.rs](tests/ports.rs) | tests that compare the shell with `dash`, and the programs of `ports/` with the same on Linux |
| [tests/os_test.rs](tests/os_test/README.md) | os-test, a public suite for POSIX.1-2024, and the tests of it that are not good yet |
| [tests/utilities.rs](tests/utilities.rs) | scripts that use the utilities, whose output is that of the same script on the host with those of GNU |
| [tests/session.rs](tests/session.rs) | `init`, `login`, `passwd` and `su`, with someone at the keyboard |
| [tests/network.rs](tests/network.rs) | two machines and a cable, which may lose frames |
| [tests/journal.rs](tests/journal.rs) | stops the machine after each write to the disk, and checks the file system each time |
| [tests/objc.rs](tests/objc.rs) | tests of `libtobjc`, the [TObjC](../tobjc/README.md) runtime, on the system |

## The programs

Milestone M6 wrote the utilities in [Triune Objective-C](../tobjc/README.md), over the system layer `System` ([ADR-0036](../docs/adr/0036-tobjc-system-layer.md)). They keep the output, exit status and error messages of their C versions, which git's history holds. Since milestone M7 the system layer throws a `TOSystemError`, and each utility catches it with `do`/`catch` and writes it with `report(program:)` ([ADR-0037](../docs/adr/0037-tobjc-errors-and-defer.md#7-the-system-layer)).

Only critical programs are in C ([ADR-0101](../docs/adr/0101-tobjc-unless-critical.md)); the list is closed.

| Programs | Language | Why |
|----------|----------|-----|
| `basename`, `cat`, `chmod`, `chown`, `clear`, `cmp`, `cp`, `cut`, `date`, `describe`, `diff`, `dirname`, `echo`, `env`, `fetch`, `find`, `grep`, `halt`, `head`, `hello`, `httpd`, `id`, `kill`, `ln`, `ls`, `make`, `man`, `mkdir`, `mkfifo`, `mv`, `named`, `nc`, `net`, `nice`, `ping`, `printf`, `profile`, `ps`, `pwd`, `readlink`, `renice`, `rm`, `sed`, `sleep`, `sort`, `stty`, `sync`, `tail`, `tar`, `tee`, `test` (also `/bin/[`), `touch`, `tr`, `trace`, `tty`, `uname`, `uniq`, `wc`, `window`, `xargs`, `yes` | TObjC | the utilities, which show the language ([ADR-0042](../docs/adr/0042-file-calls-and-utilities.md), [ADR-0092](../docs/adr/0092-utilities-regex-and-processes.md)); `trace` shows the system calls of a program and `profile` where its time goes ([ADR-0121](../docs/adr/0121-traces-counters-and-samples.md)) |
| `tas`, `tld` | TObjC | the assembler and the linker, which make programs on Triune OS itself ([ADR-0123](../docs/adr/0123-assembler-and-linker-on-triune-os.md)) |
| `cc` | TObjC | a compiler of a small C, which assembles and links as well ([ADR-0124](../docs/adr/0124-a-small-c-on-triune-os.md)) |
| `calc`, `edit`, `files`, `gallery`, `more`, `snake`, `trits` | TObjC, over `TUI` | full-screen programs in the terminal (milestones M11, M13, M18 and M19), built from the views, windows and controls of the kit of [tui.md](tui.md) ([ADR-0048](../docs/adr/0048-tui-library.md), [ADR-0054](../docs/adr/0054-tui-kit.md)); `calc`, `trits`, `files` and `edit` are described by what they show ([ADR-0066](../docs/adr/0066-views-from-descriptions.md)) |
| `windows` | TObjC, over `Canvas` | the window server: it has the screen, the keys and the mouse, and joins the windows of the programs that connect to its socket ([ADR-0099](../docs/adr/0099-window-server.md)) |
| `workspace` | TObjC, over `Programs` | the desktop on the screen: folders, and a Dock that starts the programs of `/apps`, each a process with its own windows and menu (milestones M15 to M27, [ADR-0058](../docs/adr/0058-kit-over-pixels.md), [ADR-0062](../docs/adr/0062-the-workspace.md), [ADR-0064](../docs/adr/0064-day-night-and-depth.md), [ADR-0099](../docs/adr/0099-window-server.md)) |
| `/apps`: `Calculator`, `Edit`, `Fractal`, `Gallery`, `Interface Builder`, `Librarian`, `Logic Lab`, `Monitor`, `Paint` (also `/bin/paint`), `Preferences`, `Terminal`, `TISA Explorer`, `Trit Inspector`, `Users`, each a bundle `NAME.app` ([ADR-0106](../docs/adr/0106-programs-as-bundles-and-preferences.md)) | TObjC, over `Programs`, from [user/apps/](user/apps/) | the programs of the desktop. They run from a shell too: in Terminal their windows join the others, and elsewhere they bring a server of their own. `Paint` draws pictures ([ADR-0075](../docs/adr/0075-pictures-in-windows.md)), `Terminal` runs `sh` in a window ([ADR-0089](../docs/adr/0089-pseudo-terminals-and-terminal.md)), and `TISA Explorer` and `Logic Lab` show instructions and gates ([ADR-0122](../docs/adr/0122-tisa-explorer-and-logic-lab.md)) |
| `su`, `passwd`, `login` | Tri-C | they run as `root` for others, so they hold as little as they can ([ADR-0086](../docs/adr/0086-owners-and-modes.md), [ADR-0093](../docs/adr/0093-init-sessions-and-passwords.md)) |
| `useradd`, `usermod`, `userdel`, `groupadd`, `groupdel` | TObjC | they change the users and the groups, for `root` itself, over the module `Accounts` ([ADR-0125](../docs/adr/0125-users-who-share-a-machine.md)) |
| `welcome` | TObjC, over `Programs` | the login screen, which has no rights: `login -w` starts it as the user `welcome`, and checks the passwords itself ([ADR-0125](../docs/adr/0125-users-who-share-a-machine.md)) |
| `zoo`, `shapes` | TObjC | demos of the language |
| `sums` | TObjC | adds 0.1 ten thousand times in `float`, `double`, `__tfloat` and `__tdouble`, and shows each sum, its error and its time ([ADR-0104](../docs/adr/0104-ternary-real-types.md)) |
| `init` | Tri-C | the first process: it must work when everything else fails ([ADR-0033](../docs/adr/0033-tobjc-userland.md#what-is-written-in-tobjc-and-what-stays-in-c)) |
| `sh` | TObjC | the shell, over the processes, pipes and redirection of the system layer (milestone M8, [ADR-0039](../docs/adr/0039-tobjc-processes-and-the-shell.md)); its language, with control flow, functions and scripts, is in [sh.md](sh.md) ([ADR-0043](../docs/adr/0043-shell-language.md), [ADR-0071](../docs/adr/0071-shell-scripts.md)) |
| `zforth`, `kilo`, `lua` | C, by others | programs that were not written for Triune OS (milestone M21, [ADR-0072](../docs/adr/0072-programs-from-elsewhere.md), [ports/](ports/README.md)) |
| `fault`, `spin` | Tri-C | they test the kernel with C on purpose: a store through a null pointer, a loop that never yields |
| `awk` | TObjC | the language for texts in fields ([ADR-0097](../docs/adr/0097-awk.md)), a tree of objects that is walked |
| `true`, `false` | Tri-C | the smallest programs, against which the others are measured |

The libraries `libc`, `libtobjc` and `libkit` take 292 844, 96 332 and 980 792 octets, once for all programs ([ADR-0083](../docs/adr/0083-shared-libraries.md)). Over them a TObjC utility takes 1 000 to 77 000 octets, `awk` 250 154 and `sh` 310 902; `true`, which uses no library, takes 1 964. Programs are linked with collection, and their classes keep only the methods whose selectors the program names ([ADR-0040](../docs/adr/0040-sections-collection-and-method-pruning.md)).

The comment at the head of a program is its manual page: `tos` writes it to `/usr/share/man`, where `man NAME` finds it (ADR-0092). The documents of this repository are in `/usr/share/doc/triune`, for Librarian.

## Running it

```bash
cargo run --release -p tos -- run
```

`tos run` builds the firmware, the kernel and, the first time, the system disk into `os/build/`, then boots them on TVM with the console in the terminal. It sets the terminal so that each key goes straight to the kernel, which echoes and edits lines itself, and restores it afterwards.

| Option | Does |
|--------|------|
| `--fresh` | builds a new `disk.img`; without it, the disk of the last run is kept, with what the system wrote, unless its file system is of an older format: then `tos run` warns, keeps it as `disk.old1.img`, and builds a new one |
| `--display` | also shows the machine's screen in a window, on Linux with X11 or XWayland; its keys reach the console and its mouse the pointer. The session starts in the Workspace, and Log Out stops the machine |
| `--shell` | with `--display`, starts in the shell; Log Out then goes back to it |
| `--disk-latency TICKS` | how long a transfer of the disk takes, in microseconds; 100 by default, about what an SSD takes |
| `--epoch SECONDS` | the clock's time at reset, in seconds since 1970; the host's time by default |
| `--no-realtime` | let the clock count instructions, as the tests do; by default it follows the host's clock, so `sleep 1` lasts a second |
| `--harts N` | how many harts the machine has, 1 to 9; 3 by default |
| `--cable FOLDER` | joins the machines that name the same folder, on this computer and without its network ([ADR-0116](../docs/adr/0116-network-card-and-cable.md)); each needs a `DIR` of its own, for its disk |
| `--ram TRYTES` | the RAM size, a multiple of 19 683 |
| `DIR` | builds and runs in DIR instead of `os/build/` |

`exit`, or Ctrl-D on an empty line, stops the machine, and `tos` exits with its status. Ctrl-C interrupts the program in the foreground, not the shell. Since Ctrl-C goes to Triune OS, a machine that no longer answers is stopped from another terminal, by killing `tos`.

`tos fsck IMAGE` says what is wrong with the file system of a disk image, and changes nothing. A machine that was stopped at any moment leaves nothing wrong.

`tos DIR` only builds, and `tvm` runs what it built:

```bash
cargo run --release -p tos
cargo run --release -p tvm -- --firmware os/build/firmware.tim --disk os/build/disk.img os/build/kernel.tim
```

The session is that of the user `me`, in `/home/me`, as `/etc/autologin` says. The rest of the disk belongs to `root`: `su` starts a shell of `root`, and `su -c 'COMMAND'` runs one command. The first `su` asks for a new password of `root`, and all others ask for that one; until then `login` says that there is none; `me` has none until `passwd` gives one. A session has the console, the screen and the pointer to itself ([ADR-0125](../docs/adr/0125-users-who-share-a-machine.md)). `/etc/inittab` says what the first process runs: with `respawn` in place of `last` there, `login` asks who comes next when a session ends, and `su -c halt` stops the machine; `console::respawn:/bin/login -w` asks in a window, and its session is the workspace ([ADR-0093](../docs/adr/0093-init-sessions-and-passwords.md)).

## The kernel

| Module | Role |
|--------|------|
| `start.s` | entry, trap vectors `uservec` and `kernelvec`, `swtch`, control registers, firmware calls |
| `main.c` | boot |
| `kalloc.c` | free physical pages, and a count of the holders of each page, and the pages that are promised |
| `vm.c` | page tables; `copyin` and `copyout`, which walk a process's tables in software |
| `hart.c` | the harts, the lock of the kernel, and the calls from one hart to another ([ADR-0113](../docs/adr/0113-one-lock-and-a-fair-scheduler.md)) |
| `trace.c` | `/dev/trace`, which says what processes do ([ADR-0121](../docs/adr/0121-traces-counters-and-samples.md)) |
| `proc.c` | processes, the scheduler, which gives each its share, `sleep` and `wakeup`, `fork`, `exit`, `wait`, `kill` |
| `trap.c` | traps from U and S, the timer, the interrupt controller |
| `syscall.c`, `sysproc.c`, `sysfile.c`, `sysmem.c` | the system calls |
| `space.c` | address spaces: regions, page faults, copying on write |
| `object.c` | pages that processes share: of executables, of mapped files, and shared memory |
| `exec.c` | starting an executable |
| `signal.c` | signals: delivery, handlers, masks, alarms, process groups |
| `time.c` | the clocks: `clock_gettime`, `nanosleep` and `utimensat` |
| `cred.c` | users, groups and modes ([ADR-0086](../docs/adr/0086-owners-and-modes.md)) |
| `screen.c`, `poll.c` | `/dev/screen` and `/dev/pointer` (ADR-0055), and `ppoll` |
| `tty.c` | terminals: the line discipline, sessions, pseudo-terminals ([ADR-0089](../docs/adr/0089-pseudo-terminals-and-terminal.md)) |
| `console.c`, `disk.c` | the drivers of the console and of the disk |
| `bio.c`, `log.c`, `fs.c`, `file.c`, `pipe.c`, `socket.c` | the block cache, the journal ([ADR-0084](../docs/adr/0084-a-journal.md)), the file system, open files, pipes, the calls of sockets and the local ones ([ADR-0098](../docs/adr/0098-local-sockets.md)) |
| `net.c`, `tcp.c` | the network ([ADR-0117](../docs/adr/0117-the-network-in-the-kernel.md)) |
| `printf.c`, `string.c` | output and memory routines |

Design points ([ADR-0028](../docs/adr/0028-triune-os-kernel.md)):

- **Every address space has the kernel in it.** Root entry 0 of every page table is one superpage that maps the kernel's half, pages −265 720 … 265 720, to themselves, without `U`. Programs live from `0h3000000` (= 1162261467) up, in root entry 1, so a trap needs no change of `satp`. Root entry −1 holds the kernel stacks of the threads, made with the first thread that uses each ([ADR-0114](../docs/adr/0114-threads.md)).
- **One hart at a time is in the kernel.** Programs run on all harts, 3 with `tos run`; a trap takes the one lock of the kernel.
- **The kernel is not preemptive.** It runs with interrupts off and switches processes only in `sleep`, `yield` and `exit`; the scheduler takes interrupts while it waits with `WFI`. While a process sleeps until the disk has moved a block, the others run their programs, and wait if they need the kernel ([ADR-0087](../docs/adr/0087-a-disk-that-takes-time.md)). So no data structure needs a lock of its own.
- **The kernel never trusts a user pointer.** `copyin` and `copyout` walk the process's tables; a bad pointer is `EFAULT`.
- **Words for the machine, octets for programs.** Page tables, inodes and directories are made of words; files and pipes hold octets, one per tryte.

## Building

`tos` ([src/lib.rs](src/lib.rs)) compiles the C files with `tricc`, assembles the TAS files and links them with `tld`:

- the kernel at `0h2000` (= 39366), `start.s` first and `end.s` last, so that `kernel_end` marks the first free page;
- the shared libraries `libc`, `libtobjc` and `libkit`, whole, at `0h3400000`, `0h3500000` and `0h3600000` ([ADR-0083](../docs/adr/0083-shared-libraries.md));
- each program as an executable at `0h3000000`, with `crt0.s` or, in TObjC, `start.s`, and the libraries it uses, collecting the sections it cannot reach ([ADR-0040](../docs/adr/0040-sections-collection-and-method-pruning.md)). `init`, `true` and `false` use no library and carry what they need.

`tos::mkfs::Fs` builds file systems, and `tos::mkfs::check` tells what is wrong with one; `tos::system_disk` builds the system disk with every program in `/bin` and the libraries in `/lib`. `tos::kernel_with_symbols` and `tos::program_symbols` give the labels of the kernel and of a program. Three tools in `os/tests/measure.rs`, ignored by default, use them: `instructions` counts those of a few shell sessions, `profile` shows where a session spends its time, in the kernel and in each program, and `sizes` lists what `sh` and `ls` are made of:

```bash
cargo test --release -p tos --test measure -- --ignored --nocapture --test-threads=1
```
