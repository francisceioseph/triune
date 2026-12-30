# Roadmap

> **Informative.** Milestones are ordered by dependency, not dated. Each one ends with something that can be demonstrated.

## M0: Foundations *(done)*

- [x] Repository, contribution process, ADR process
- [x] Teaching material: balanced ternary, ternary logic, history
- [x] Draft: data types, programmer model, memory model, encoding formats
- [x] Chapter 5 draft: semantics of every base instruction, with opcode assignments
- [x] Review of ADR-0002 to ADR-0010, moving them to *Accepted*

**Demo:** a reader can hand-assemble a small program from the specification alone.

## M1: TVM core and assembler

- [x] Decisions: Rust, monorepo, code license ([ADR-0011](../adr/0011-rust-monorepo-and-code-license.md))
- [x] Chapter 9 draft: minimal environment (memory map, reset, `ECALL` services, image format)
- [x] TVM: unprivileged CPU (base set and extension "B"), flat memory, the minimal environment of chapter 9 ([tvm/README.md](../../tvm/README.md))
- [x] Chapter 10 draft: assembly language ([ADR-0014](../adr/0014-assembly-language.md))
- [x] TAS: assembler and disassembler ([tas/README.md](../../tas/README.md))
- [x] Reference model and conformance tests for every base instruction ([tref/README.md](../../tref/README.md), [conformance/README.md](../../conformance/README.md))

**Demo:** "Hello, world" and a recursive Fibonacci in assembly running on TVM. *(Both run: [hello.s](../../tas/examples/hello.s), [fib.s](../../tas/examples/fib.s).)*

## M2: Binary interoperability and C

- [x] Chapter 6 draft: extension "B"
- [x] Decisions: C data model, calling convention, object format, compiler ([ADR-0015](../adr/0015-c-data-model.md) to [ADR-0019](../adr/0019-tri-c-ternary-operators.md))
- [x] Chapter 11 draft: C ABI (types, calling convention, stack layout) ([spec/11-c-abi.md](../../spec/11-c-abi.md))
- [x] Chapter 10: sections, relocations, character literals, constants and expressions, macros and inclusion ([ADR-0020](../adr/0020-assembly-sections-and-expressions.md))
- [x] Chapter 12 draft: object format and linking ([ADR-0021](../adr/0021-text-objects-and-fixed-layout.md)); `tas -c` and the TLD linker ([tld/README.md](../../tld/README.md))
- [x] `tricc`: the Tri-C compiler, implementing the BiT model ([ADR-0022](../adr/0022-tricc-design.md), [tricc/README.md](../../tricc/README.md))
- [x] `tricc` runtime (`crt0.s`, `rt.s`) and freestanding headers

**Demo:** a freestanding C program (no libc) compiled and run on TVM: [`tricc/examples/demo.c`](../../tricc/examples/demo.c).

## M3: Privileged architecture

- [x] Chapter 7: privilege modes, traps, interrupts, control registers ([ADR-0023](../adr/0023-privileged-architecture.md))
- [x] Chapter 8: virtual memory and page tables, `LR`/`SC` ([ADR-0024](../adr/0024-virtual-memory-and-atomics.md))
- [x] Chapter 9: the full TVM platform (console, timer, firmware in TAS, boot protocol), next to the minimal environment ([ADR-0025](../adr/0025-full-platform-and-firmware.md))

**Demo:** a bare-metal monitor that takes timer interrupts and runs a user-mode program in its own address space: [`firmware/examples/monitor.s`](../../firmware/examples/monitor.s), which runs three.

## M4: Triune OS

- [x] Kernel: processes, system calls, scheduler ([ADR-0028](../adr/0028-triune-os-kernel.md), [os/](../../os/README.md))
- [x] Interrupt controller and block device (chapter 9) ([ADR-0026](../adr/0026-interrupt-controller-and-disk.md))
- [x] Executable format for programs loaded by the OS ([ADR-0027](../adr/0027-executable-format.md))
- [x] File system and block driver ([ADR-0029](../adr/0029-triune-os-file-system.md))
- [x] libc subset, shell, core utilities
- [x] POSIX conformance work: what is covered and what is missing ([os/posix.md](../../os/posix.md))

**Demo:** booting Triune OS to a shell prompt in TVM. *(It boots: [os/README.md](../../os/README.md#running-it); the test `the_m4_demo_boots_to_a_shell` replays a session.)*

## M5: Triune Objective-C

- [x] Decisions: the language, its compiler and the scope of the first version ([ADR-0030](../adr/0030-triune-objective-c.md)); the runtime ABI ([ADR-0031](../adr/0031-tobjc-runtime-abi.md)); the language definition ([tobjc/language.md](../../tobjc/language.md))
- [x] `libtobjc`: classes, `to_msgSend` as a trampoline in TAS, reference counts, tested with hand-written C ([tobjc/README.md](../../tobjc/README.md))
- [x] `tobjc` core: classes, properties, methods, bracket and dot calls, `self`, `super`, `nil`, strings ([os/user/bin/zoo.to](../../os/user/bin/zoo.to) runs from the shell)
- [x] Types: nullability, protocols, extensions, modules and `.toi` interfaces ([ADR-0032](../adr/0032-tobjc-modules-and-types.md); [os/user/bin/shapes.to](../../os/user/bin/shapes.to) imports [os/user/lib/to/Shapes.to](../../os/user/lib/to/Shapes.to))
- [x] ARC: retain and release inserted by the compiler, owned results, `weak`, `unowned` ([ADR-0034](../adr/0034-tobjc-arc.md); [os/user/bin/zoo.to](../../os/user/bin/zoo.to) ends with no object alive)
- [x] Ternary control flow (`branch`, `<=>`, `tribool`), literals, the Foundation classes in TObjC, and generic collections ([ADR-0035](../adr/0035-tobjc-ternary-control-and-foundation.md); [os/user/bin/zoo.to](../../os/user/bin/zoo.to) keeps its animals in a `TOArray<Animal>`)

**Demo:** an object-oriented TObjC program, compiled through Tri-C, run from Triune OS's shell. Done: `zoo` and `shapes` run from the shell, and the boot test checks their output.

## M6: Userland in TObjC

Decided in [ADR-0033](../adr/0033-tobjc-userland.md). It starts after M5's ARC and Foundation.

- [x] Decisions: the classes of the system layer and their methods, in their own ADR ([ADR-0036](../adr/0036-tobjc-system-layer.md))
- [x] System layer in `os/user/lib/to/`: `TOFile`, `TODirectory`, `TOPath`, `TOProcess`, `TOError`, with `TOData` and `TOFileStatus` ([os/user/lib/to/System.to](../../os/user/lib/to/System.to))
- [x] `wc` and `ls` in TObjC, with the same output as their C versions
- [x] The other utilities in TObjC, one at a time; [os/README.md](../../os/README.md#the-programs) lists what stays in C and why
- [x] The sizes of the system disk's executables, measured ([ADR-0036](../adr/0036-tobjc-system-layer.md#sizes-measured-after-m6d)); shared libraries are not needed for space yet

**Demo:** the shell runs the system's utilities, written in TObjC, with the same session as M4's. Done: `the_m4_demo_boots_to_a_shell` replays M4's session unchanged on a system disk whose utilities are in TObjC.

## M7: Errors in TObjC

Decided in [ADR-0037](../adr/0037-tobjc-errors-and-defer.md).

- [x] Decisions: what is thrown, how the error travels in the C, where `try` is written ([ADR-0037](../adr/0037-tobjc-errors-and-defer.md))
- [x] `defer`, run on every exit of its scope ([os/tests/objc/errors.to](../../os/tests/objc/errors.to))
- [x] `throws`, `throw`, `try`, `try?`, `try!` and `do`/`catch`, with `TOError` in the Foundation ([os/tests/objc/errors.to](../../os/tests/objc/errors.to))
- [x] The system layer throws `TOSystemError`, and the utilities catch it, with the same output ([os/user/lib/to/System.to](../../os/user/lib/to/System.to))

**Demo:** the utilities report their errors with `do`/`catch`, and the boot tests pass with the same text. Done.

## M8: The shell in TObjC

Decided in [ADR-0038](../adr/0038-tobjc-string-interpolation.md) and [ADR-0039](../adr/0039-tobjc-processes-and-the-shell.md).

- [x] String interpolation, `"pid \(pid)"` ([os/tests/objc/interpolation.to](../../os/tests/objc/interpolation.to))
- [x] Processes in the system layer: `fork`, `exec`, `wait`, pipes and redirection ([os/tests/objc/processes.to](../../os/tests/objc/processes.to))
- [x] `sh` in TObjC, with the same output ([os/user/bin/sh.to](../../os/user/bin/sh.to))

**Demo:** the boot tests pass with `sh` written in TObjC. Done.

## M9: Smaller programs

Decided in [ADR-0040](../adr/0040-sections-collection-and-method-pruning.md).

- [x] Sections named by kind and suffix, and `tld --gc-sections` ([spec §12.4](../../spec/12-objects-and-linking.md#124-linking))
- [x] `tricc` gives each function and each item of data its own section, and `tos` links programs with collection
- [x] `tobjc` leaves out the methods whose selector the program never names

**Demo:** the boot tests pass with the same text, and the programs of `/bin` are less than half their size. Done.

## M10: Userland and POSIX

Triune OS moves toward POSIX ([ADR-0003](../adr/0003-posix-and-binary-interop.md)) in four areas; [os/posix.md](../../os/posix.md) tracks what is covered.

- [x] An environment: `envp`, `getenv` and `setenv`, `PATH`, and `env` ([ADR-0041](../adr/0041-environment.md))
- [x] Files: `rename`, `link`, `access`, `ftruncate`; the utilities `mv`, `ln`, `touch`, `head`, `tail`, `sort`, `uniq`, `tee` and `test` ([ADR-0042](../adr/0042-file-calls-and-utilities.md))
- [x] The shell: variables, `export`, `$?`, globbing, `&&`, `||`, `if`, `while` and `for` ([ADR-0043](../adr/0043-shell-language.md), [os/sh.md](../../os/sh.md))
- [x] Time: a real-time clock on the full platform, `clock_gettime`, `nanosleep`, file times, `date` and `sleep` ([ADR-0044](../adr/0044-clock-and-time.md))
- [x] Signals: handlers, masks, `alarm`, `pause`, process groups, and Ctrl-C to the foreground job ([ADR-0045](../adr/0045-signals-and-process-groups.md))

**Demo:** a session that uses variables, a `for` over a glob, `sort | uniq -c`, `date`, `sleep`, and a Ctrl-C that stops a program and leaves the shell running: the boot tests of `os/tests/boot.rs` run each of these. Done.

## M11: The terminal

Full-screen programs on Triune OS, in the terminal of `tos run`.

- [x] The size of the terminal in the console's `ROWS` and `COLUMNS`, `TIOCGWINSZ` and `SIGWINCH`; a real-time mode in TVM, on in `tos run` ([ADR-0046](../adr/0046-console-size-and-real-time.md))
- [x] `termios`: canonical and raw input, echo, signals, `VMIN` and `VTIME`; `tcgetattr`, `tcsetattr`, `isatty`, and `stty` ([ADR-0047](../adr/0047-termios.md))
- [x] A text user interface in TObjC: a screen that sends only what changed, keys, and views; the pager `more` ([ADR-0048](../adr/0048-tui-library.md), [os/tui.md](../../os/tui.md))
- [x] Line editing in `sh`: the cursor keys, history and completion with Tab ([os/sh.md](../../os/sh.md#editing-the-line))
- [x] `edit`, a full-screen text editor
- [x] `calc`, a calculator that shows decimal, balanced ternary and heptavintimal, and `snake`, a game

**Demo:** in `tos run`, `edit` writes a file, `more` pages through it, the shell recalls and completes commands, `calc` shows 36 as `0t1100`, and `snake` runs at a real-time pace and redraws when the window changes size. The boot tests check each program's screens. Done.

## M12: The languages

What writing M10 and M11 showed that Tri-C and TObjC lacked.

- [x] A binary value of at most 32 bits becomes a word without a cast ([ADR-0049](../adr/0049-binary-values-become-words.md)), and `size_t` is 32 bits wide ([ADR-0050](../adr/0050-32-bit-sizes.md))
- [x] Errors that show the source line and the chain of `#include`s, and C errors reported at the line of the TObjC module
- [x] Four fixes to TObjC, among them `try` in a branch of `?:` ([ADR-0051](../adr/0051-tobjc-small-fixes.md))
- [x] Closures, which capture by value, and `sort(by:)` ([ADR-0052](../adr/0052-tobjc-closures.md))
- [x] A faster runtime, and better code from `tricc` ([ADR-0053](../adr/0053-faster-tobjc-runtime.md))
- [x] Smaller programs, and `tld --map` to see what they are made of

**Demo:** `sort` orders its lines with a closure. An empty line in `sh` takes 31 164 instructions instead of 155 879, `ls -l /bin` 3.6 million instead of 10.1, and the programs of `/bin` are 28% smaller. Done.

## M13: A user-interface kit

The kit of the roadmap, in the style of NeXTSTEP's Application Kit, over the terminal of M11 ([ADR-0054](../adr/0054-tui-kit.md), [os/tui.md](../../os/tui.md)).

- [x] Views in a tree, each drawn from its own corner and cut at its edges; windows that stack; a chain of responders, with Tab and Shift-Tab; springs and struts
- [x] Controls that call closures: buttons, boxes to check, fields of text, lists, views that scroll, and modal alerts
- [x] The mouse: clicks, double clicks and the wheel, in xterm's mode 1006
- [x] `more`, `edit`, `calc` and `snake` built from the kit
- [x] `files`, which browses folders, opens files in `more` or `edit`, and renames and deletes them

**Demo:** in `tos run`, `files /bin` lists the programs, and a double click opens one in `more`. `edit` asks in an alert whether to save, and its buttons answer to clicks. `calc` takes an expression again from its history, and `snake` asks whether to play again. Done.

## Toward a graphical workspace

The goal: a desktop in the spirit of NeXTSTEP, with a modern look in the style of Ant Design. The steps below are ordered by return on effort. Each design choice in them is still open and needs an ADR.

Since M14 the platform has a screen of pixels and a pointer of its own, and since M15 the kit of M13 draws there as well as in the terminal.

### M14: A screen, a pointer and a blitter

[ADR-0055](../adr/0055-screen-pointer-blitter.md).

- [x] A screen in [spec §9.8](../../spec/09-platform.md#screen): a framebuffer of 640 × 480 pixels in RAM, a tryte a pixel, three trits a channel
- [x] A pointer: moves, presses, releases and the wheel, as a queue of events with an interrupt
- [x] A blitter that runs lists of commands: fill and copy rectangles, blended by a weight, and draw ternary masks, whose −1 trits are a background and whose 0s are clear; and a cursor drawn by the device
- [x] A host display: `tdisplay`, a window over the X11 protocol written with only `std`, which `tos run --display` opens
- [x] `/dev/screen`, `/dev/pointer` and `ppoll` in Triune OS, and `Pixels`, a TObjC module over them
- [x] A measure of what drawing costs: filling the whole screen takes 1 843 instructions, where a loop over its pixels would take about 3.5 million

**Demo:** in `tos run --display`, `paint` draws rectangles with shadows, picks colors from a palette of 27, and blends by a weight that the wheel changes; the cursor follows the mouse. Done.

### M15: The kit over pixels

[ADR-0058](../adr/0058-kit-over-pixels.md).

- [x] A graphics context in the kit, with two back ends: the cells of the terminal and the pixels of the framebuffer. `TOView`, `TOWindow`, the chain of responders, the controls, springs and struts carry over almost whole; this is where M13 pays off.
- [x] Text: a proportional bitmap font, with simple kerning. It needs no floating point.
- [x] Windows that overlap: dragging, order of stacking, and repainting only the regions that changed, in one process

**Demo:** in `tos run --display`, `desk` runs `calc` and `files` in windows that move and overlap. Done.

### M16: The look

[ADR-0059](../adr/0059-look-of-the-kit.md).

- [x] The design tokens of Ant Design, not its code (it is a React library, under MIT): the primary blue `#1677ff`, a radius of 6 px, a grid of 8 px, text at 14 px, soft shadows
- [x] Controls in that style: buttons (primary, default, dashed, danger), inputs, selects, tables, modals and tabs
- [x] `files` with a table, sorted by any column

**Demo:** `gallery` shows every control in the terminal, and `desk` shows the same window on the screen, beside `calc` and `files` in the new style. Done.

### M17: The Workspace

- [x] A screen of 1024 × 768 pixels ([ADR-0061](../adr/0061-a-larger-screen.md))
- [x] A Dock, and the vertical menus of NeXTSTEP, in `workspace`, where `tos run --display` starts ([ADR-0062](../adr/0062-the-workspace.md))
- [x] `files` as the file viewer of the Workspace, in columns or as a table
- [x] Moving and copying files, with the mouse and the keyboard

**Demo:** a session that starts in the Workspace, opens programs from the Dock, and moves files between folders. Done.

### M18: A design of its own

- [x] Letters and icons with smooth edges, from Noto Sans ([ADR-0063](../adr/0063-smooth-letters-and-icons.md))
- [x] A look by day and by night, kept between sessions ([ADR-0064](../adr/0064-day-night-and-depth.md))
- [x] Commands with Alt, and letters that find names ([ADR-0065](../adr/0065-alt-commands.md))
- [x] Windows described by what they show, in TObjC as it is ([ADR-0066](../adr/0066-views-from-descriptions.md))
- [x] The Calculator written again that way, and the Trit Inspector, `trits`

**Demo:** a session in the Workspace goes to the night, opens the Calculator and the Trit Inspector, and changes a number by clicking on its trits. After Log Out, the next session starts by night. Done.

### M19: Files and Edit

- [x] Log Out closes the window of the machine ([ADR-0067](../adr/0067-log-out-ends-the-session.md))
- [x] Changes of files that can be undone, and a Bin ([ADR-0068](../adr/0068-undo-and-the-bin.md))
- [x] Files with a toolbar, a shelf, an Inspector and a search ([ADR-0069](../adr/0069-files-as-a-scene.md))
- [x] One editor for the terminal and the screen, which keeps changes that were not saved ([ADR-0070](../adr/0070-one-editor-that-keeps-changes.md))

**Demo:** a session in the Workspace deletes a file and brings it back, changes another in Edit, closes it without saving, finds the change there when it opens again, and saves it. Log Out closes the window. Done.

### M20: Paint

- [x] `paint` written again as a window of the Workspace, in the look of M18, with pictures of pixels in the canvas ([ADR-0075](../adr/0075-pictures-in-windows.md))
- [x] Pictures kept in PPM files, which Files opens in Paint ([ADR-0076](../adr/0076-pictures-in-ppm-files.md))

**Demo:** a session in the Workspace opens Paint from the Dock, draws with its seven tools, undoes a stroke, saves the picture in `/home`, goes back to the other windows, and Files opens the picture again in Paint. Done.

### Programs for the desktop

The terminal versions of `files`, `edit`, `calc` and `snake` exist today. *Status* names the milestone that plans each of the others; an idea has none yet.

| Program | Does | Status |
|---------|------|--------|
| **The desktop** | | |
| Workspace | Browses files and starts programs, with the Dock | `workspace` (M17, M19) |
| Terminal | Runs `sh` in a window, so the desktop no longer needs the host's terminal | M25 |
| Edit | Edits text | `edit`, and in `workspace` (M19) |
| Calc | Calculates in decimal, balanced ternary and heptavintimal | `calc`, and in `workspace` (M18) |
| Preferences | Sets colors, the background and the clock | in `workspace` (M28) |
| Fractal | Draws the Mandelbrot set with a task for each strip | in `workspace` (M29) |
| Monitor | Shows processes and memory, and ends one | in `workspace` (M28) |
| **Ternary** | | |
| Trit Inspector | Shows a number in decimal, balanced ternary and heptavintimal; a click on a trit changes it | `trits`, and in `workspace` (M18) |
| Librarian | Searches and reads the specification and the teaching material inside Triune OS | in `workspace` (M28) |
| Logic Lab | Connects ternary gates and shows their truth tables | in `workspace` (M31) |
| TISA Explorer | Assembles an instruction, shows its encoding, and runs it step by step | in `workspace` (M31) |
| **Play** | | |
| Paint | Draws pictures with the mouse, and keeps them in PPM | `paint`, and in `workspace` (M20) |
| Icon Builder | Draws icons as ternary masks | idea |
| Mandelbrot | Explores the set in fixed point | idea |
| Games | `snake`, and others | `snake`, to move to pixels |

Mail and a web browser need the network of M30, and an interface builder the kit of M28.

## M21: Software we did not write

The goal is that existing C programs and shell scripts run on Triune OS, not that it covers all of POSIX: each program chosen decides what is added, and [os/posix.md](../../os/posix.md) tracks it.

- [x] `sh`: scripts in files, functions, `case`, `$(…)`, arithmetic, here-documents and descriptors ([ADR-0071](../adr/0071-shell-scripts.md))
- [x] [zForth](../../os/ports/zforth/PORT.md), a small Forth, built from its own source, and what it needs of the C library and the preprocessor ([ADR-0072](../adr/0072-programs-from-elsewhere.md), [ADR-0073](../adr/0073-c-for-ported-programs.md))
- [x] [kilo](../../os/ports/kilo/PORT.md), an editor for the terminal, in the same way, with one line changed
- [x] What scripts from elsewhere still missed: `/dev/null`, `printf`, and more than 16 arguments ([ADR-0074](../adr/0074-null-device-and-longer-arguments.md))

**Demo:** a shell script in a file runs a program in zForth and uses its result, and kilo edits the script.

## From M22 on: Unix, NeXTSTEP, and what came after

M4 to M21 went wide: a shell, a language, a kit, a desktop. The next milestones go deep. They make the system hold up under programs that misbehave, cover POSIX by measure and not by example, and turn the Workspace from one program into a desktop of many.

**Status:** Proposed. Each choice named *Open* below needs an ADR before code.

### What is missing today

Found by reading the kernel, the C library and the kit, and by running small C programs on the system, in December 2026.

| Gap | What happens | Milestone |
|-----|--------------|-----------|
| A program can stop the machine | Four processes that open 13 files each run past the 48 inodes in memory: `panic: iget: no inodes`. A failed disk transfer is a panic too | M22 |
| The system disk is full when it is built | 2158 of 2187 blocks are used. 63 423 octets are left, and a picture of Paint takes 540 686 | M22 |
| Data is lost without a sign | Two files open with `O_APPEND` write over each other; a write to a pipe that a signal interrupts returns `EINTR` after 2100 octets went through | M22 |
| Names are cut at 24 octets | Two names that differ after that are the same file, instead of `ENAMETOOLONG` | M22, M24 |
| Memory is copied and fixed | `fork` copies every page of data; the stack has 8 pages and never grows; there is no `mmap` | M23 |
| Every program carries its libraries | `echo` takes 33 690 octets and `workspace` 855 666, over half of the largest file there can be | M23 |
| A crash can corrupt the disk | There is no journal, no `fsync` and no `fsck` ([ADR-0029](../adr/0029-triune-os-file-system.md)) | M24 |
| One user, one terminal, no jobs | No permissions, sessions, pseudo-terminals or Ctrl-Z ([os/posix.md](../../os/posix.md)) | M24, M25 |
| C is a subset | No floating point, unions or bit-fields, which most programs use | M26 |
| Text is ASCII | The kit takes an octet for a character, and its font has 94 of them | M26 |
| The desktop is one process | A fault in Paint takes Edit and Files with it, and every program is known when `workspace` is built | M27 |

### What we keep, and what we learned since

| From Unix and NeXTSTEP | Learned since | Here |
|------------------------|---------------|------|
| `fork`, `exec` and small programs joined by pipes | Copy-on-write, `posix_spawn`, pages loaded when touched | M23 |
| Files in a tree of inodes | Journals or copy-on-write, so that a crash loses at most the last changes | M24 |
| Owners, groups and mode bits; `setuid` | A program should hold only the rights it needs, as with OpenBSD's `pledge` and `unveil` or FreeBSD's Capsicum | M24, M25 |
| Everything is a file | Events from many sources in one wait, and calls relative to a directory descriptor | M25 |
| Display PostScript: programs send drawing, not pixels | Buffers for each window, joined by a compositor that repaints only what changed | M27 |
| Objective-C, delegates, bundles, Services, Interface Builder | Reference counting by the compiler, null safety, interfaces that are described; the first two are here since M5, the last since M18 | M28 |
| Threads and locks | Structured concurrency, and actors | M29 |
| Tests by example | Fuzzing, faults injected on purpose, and runs that repeat exactly and can be replayed | every milestone, M31 |

The rule of M21 stays: a real program shows what is missing. What changes is that POSIX is now also measured, with a public test suite, so that gaps are found before a program meets them.

### M22: Firm ground

No program can stop the machine or lose data without an error. It comes first because everything after it builds on the kernel.

- [x] Errors where the kernel stopped the machine: the inodes in memory cannot run out, and a disk transfer that fails is `EIO` ([ADR-0077](../adr/0077-errors-instead-of-panics.md))
- [x] A larger system disk, with room for the user, and a test that checks what is free
- [x] `O_APPEND` writes at the end each time; an interrupted write returns what it wrote; writing past the end of a file leaves a hole that reads as zeros ([ADR-0078](../adr/0078-writes-that-lose-nothing.md))
- [x] The right errors for paths: `ENAMETOOLONG` and `ENOTDIR`; `getcwd` follows a directory that was renamed
- [x] Faults are signals that can be caught, such as `SIGSEGV` ([ADR-0079](../adr/0079-faults-are-signals.md)); `abort` raises `SIGABRT`; and `calloc` refuses a size that overflows
- [x] A fuzzer of system calls on TVM, with a fixed seed in CI: whatever a program asks, the kernel answers and does not panic, and the disk stays whole

**Demo:** the fuzzer makes a million calls, and the shell still answers. Paint saves a picture on a new disk.

### M23: Memory

- [x] `fork` shares pages and copies them when written; pages of a program are read from the disk when touched
- [x] A stack that grows, with a page under it that is never mapped; `sigaltstack`, so that a program can catch a stack that overflows
- [x] `mmap`, `munmap` and `mprotect`, for files and for memory shared between processes; `posix_spawn`
- [x] Shared libraries for the C library, the Foundation and the kit
- [x] Constants in pages that cannot be executed ([ADR-0027](../adr/0027-executable-format.md) left this for later)

*Decided:* a library has fixed addresses, and a program names the very one it was linked with ([ADR-0083](../adr/0083-shared-libraries.md)).

**Demo:** `fork` in a program with a large heap copies only the pages that change, and the programs of `/bin` take less than half of the disk they take today.

### M24: A file system that survives

- [x] A journal, so that each call happens whole or not at all; `fsync` and `sync`; `fsck`, as `tos fsck` on the host
- [x] Larger files, names of 255 octets, symbolic links, and the times of access and of change of status
- [x] Owners, groups, modes and `umask`, with users in `/etc/passwd` ([ADR-0086](../adr/0086-owners-and-modes.md))
- [x] A disk that takes time, by interrupt, so that other programs run meanwhile; while one waits for it, the kernel is its own ([ADR-0087](../adr/0087-a-disk-that-takes-time.md))
- [x] A test that stops the machine after each write to the disk in a session, and checks the file system every time

A journal, as in xv6 and ext3, was chosen over copy-on-write, as in ZFS ([ADR-0084](../adr/0084-a-journal.md)).

**Demo:** the machine is stopped in the middle of copying a folder. It starts again with every file whole that was copied before the last one, and nothing wrong with the disk.

### M25: POSIX by measure

- [x] The tests of [os-test](https://sortix.org/os-test/), a public suite for POSIX.1-2024 under the ISC license, built on the host and run on Triune OS by a harness of our own, since its own reaches each system over ssh; the result goes in [os/posix.md](../../os/posix.md); that page moves from POSIX.1-2017 to the edition of 2024 ([ADR-0126](../adr/0126-posix-by-the-edition-of-2024.md))
- [x] Sessions, job control (Ctrl-Z, `fg`, `bg`, `jobs`), `SA_RESTART` and `SA_SIGINFO` ([ADR-0088](../adr/0088-sessions-and-job-control.md))
- [x] Pseudo-terminals, and **Terminal**, `sh` in a window of the Workspace ([ADR-0089](../adr/0089-pseudo-terminals-and-terminal.md))
- [x] `fcntl`, `select`, `poll` on every kind of file, calls relative to a directory descriptor, `sysconf` ([ADR-0090](../adr/0090-descriptors.md))
- [x] The shell: `${NAME:-word}`, `IFS`, `trap`, `set -e`, `eval`, `local`, `getopts` ([ADR-0091](../adr/0091-the-shell-that-scripts-expect.md))
- [x] The utilities a Unix user misses first: `find`, `sed`, `cut`, `tr`, `xargs`, `ps`, `diff`, `tar`, `make`, `man`, and `grep` with regular expressions ([ADR-0092](../adr/0092-utilities-regex-and-processes.md))
- [x] `init` that starts services, takes in orphans and starts a session again, and a login ([ADR-0093](../adr/0093-init-sessions-and-passwords.md))

*Open:* how a program gives up rights it does not need, and what takes the place of `setuid`.

**Demo:** in Terminal, `make` builds a project with a port of someone else's `sed`, Ctrl-Z stops it, and `fg` goes on. `os/posix.md` shows the share of os-test that passes, and CI does not let it fall.

### M26: C and text for the world

- [x] The rest of C11 that programs use: unions, bit-fields, designated initializers, compound literals, checked `const` ([ADR-0094](../adr/0094-the-rest-of-c.md))
- [x] Floating point: `float` and `double` in Tri-C, `<math.h>`, and `printf` and `scanf` with them ([ADR-0095](../adr/0095-floating-point-in-software.md))
- [x] UTF-8 in the console, the kit, the editor and the shell, and a font with the Latin letters with accents; `<wchar.h>` and a locale ([ADR-0096](../adr/0096-text-is-utf-8.md))
- [x] An `awk` ([ADR-0097](../adr/0097-awk.md))
- [x] The same `awk` in TObjC, in place of the one in C
- [x] Lua, from its own source ([os/ports/lua](../../os/ports/lua/PORT.md))

*Open:* floating point. C programs expect the binary formats of IEEE 754, and the machine deserves a ternary one. The recommendation is both, apart: binary formats in software first, for POSIX, and a ternary format as an extension of TISA, with its own chapter and types. The second is M32.

**Demo:** Lua runs a script that computes with decimals, and Edit writes *ação*, *façade* and *Übung*.

### M27: A desktop of many programs

- [x] Local sockets (`AF_UNIX`), and descriptors passed through them ([ADR-0098](../adr/0098-local-sockets.md))
- [x] A window server in its own process: it owns the screen and the pointer, keeps the list of what each window shows, and joins them, painting only what changed ([ADR-0099](../adr/0099-window-server.md))
- [x] The kit talks to the server through a `TOContext`, as it does to the terminal and the screen today, so programs change little
- [x] The programs of the Workspace become processes. A program that ends or hangs takes only its own windows, and the Dock can start any program
- [x] A pasteboard shared by all programs, and dragging from one program to another ([ADR-0100](../adr/0100-pasteboard-and-dragging.md))

*Settled in ADR-0099:* what crosses the socket is the lists of the kit, in the spirit of Display PostScript, and pictures as copies of what changed in them.

**Demo:** a program with a fault is ended while Paint draws beside it. Text copied in Edit is pasted in Terminal.

### M32: Ternary floating point

It comes before M28. Three ADRs decide the formats ([0102](../adr/0102-ternary-real-numbers.md)), the instructions ([0103](../adr/0103-registers-and-instructions-for-real-numbers.md)) and the types ([0104](../adr/0104-ternary-real-types.md)).

- [x] A format of balanced ternary, as an extension of TISA with a chapter of its own ([spec chapter 13](../../spec/13-ternary-reals.md)). There is no sign trit, and a result is rounded by cutting trits off
- [x] The instructions in `tisa`, `tvm` and `tas`, and in `tref`, which computes them independently; tests in `conformance/`
- [x] The registers of each process, kept by the kernel, and by `setjmp`
- [x] Types of their own in Tri-C and TObjC, beside `float` and `double`, which stay binary ([ADR-0095](../adr/0095-floating-point-in-software.md)). A conversion between the two is a cast
- [x] Writing and reading them in decimal and in ternary: `<tmath.h>`, and the strings of TObjC

**Demo:** `sums` adds 0.1 ten thousand times in each type. A step takes about 410 instructions in `float`, 220 in `double` and 11 in `__tfloat` and `__tdouble`, which the machine computes itself. The sum is wrong by 0.097, 1.6 × 10⁻¹⁰, 1.3 × 10⁻⁴ and 4.4 × 10⁻¹⁶. Done.

### M28: The kit grows up

- [x] The Dock can end a program that hangs ([ADR-0105](../adr/0105-windows-put-away-and-programs-that-hang.md))
- [x] Windows that change size and are put away in the Dock
- [x] Programs as bundles, a folder with the program, its icon and what files it opens, so that Files needs no list built in ([ADR-0106](../adr/0106-programs-as-bundles-and-preferences.md))
- [x] Services: a program, or a command of the shell, offers what it does to the selection of any other ([ADR-0108](../adr/0108-services.md))
- [x] One system of defaults for every program, and **Preferences**
- [x] Documents in the kit: open, save, undo and unsaved changes, which Edit and Paint did each in their own way ([ADR-0107](../adr/0107-documents.md))
- [x] Every control reached by keyboard and named for a reader of the screen ([ADR-0109](../adr/0109-keys-and-names.md))
- [x] **Monitor** and **Librarian**
- [x] **Interface Builder**, which draws windows and writes the descriptions of [ADR-0066](../adr/0066-views-from-descriptions.md), and programs without a compiler ([ADR-0111](../adr/0111-windows-as-texts.md))

**Demo:** a student draws a window in Interface Builder, writes its actions, and starts the bundle from the Dock.

### M29: More than one hart

- [x] Threads: `pthread`, with the thread pointer `tp`, whose use [spec §11.4](../../spec/11-c-abi.md#114-registers) now names, and a call to wait on a word of memory ([ADR-0114](../adr/0114-threads.md))
- [x] TVM with several harts, taking turns in a fixed order, so that runs still repeat exactly ([ADR-0112](../adr/0112-harts-that-take-turns.md))
- [x] A kernel with a lock, so that programs run on all harts, and a scheduler that is fair and knows who is nice ([ADR-0113](../adr/0113-one-lock-and-a-fair-scheduler.md))
- [x] TObjC: `async`/`await`, tasks that end with the scope that started them, and actors ([ADR-0115](../adr/0115-tasks-and-actors.md))

**Demo:** the window server, a long copy and `Fractal`, which draws with nine tasks, run at once on three harts, and a run with the same input gives the same pictures. [Tutorial 2](../tutorial/02-work-for-three-harts.md) counts primes 2.7 times as fast with three harts as with one. Done.

### M30: A network

- [x] A network card in chapter 9, a cable for `tvm` and `tos run`, and machines joined with no host network ([ADR-0116](../adr/0116-network-card-and-cable.md))
- [x] IP, UDP and TCP, and the sockets of POSIX ([ADR-0117](../adr/0117-the-network-in-the-kernel.md))
- [x] Names, asked for with DNS ([ADR-0118](../adr/0118-names-and-pages.md))
- [x] A client and a server of HTTP ([ADR-0118](../adr/0118-names-and-pages.md))
- [x] A reader of simple pages: Librarian, with addresses of `http`

*Open:* encryption. A protocol in the clear is good for teaching and not for the open network, and code for cryptography should be ported and not written here.

**Demo:** two Triune machines on one host: one serves the teaching material, and Librarian reads it on the other. [Tutorial 3](../tutorial/03-two-machines.md) does it step by step. Done.

### M31: Seeing inside

These steps need little from the others, and each can come earlier.

- [x] Lines and names for a debugger: in objects, and in a map beside each program ([ADR-0119](../adr/0119-names-and-lines-for-a-debugger.md))
- [x] A debugger that goes back in time, [`tdb`](../../tdb/README.md): without real time TVM repeats every run exactly, so the state before any instruction can be found again ([ADR-0120](../adr/0120-a-debugger-that-goes-back.md))
- [x] A trace of system calls, and counters and samples for each process: `trace`, `profile` and `ps` ([ADR-0121](../adr/0121-traces-counters-and-samples.md))
- [x] TISA Explorer and Logic Lab, over one module that knows the instructions ([ADR-0122](../adr/0122-tisa-explorer-and-logic-lab.md))
- [x] `tas` and `tld` on Triune OS, which write what those in Rust write ([ADR-0123](../adr/0123-assembler-and-linker-on-triune-os.md))
- [x] `cc`, a compiler of a small C in TObjC: C programs are written, compiled and run there ([ADR-0124](../adr/0124-a-small-c-on-triune-os.md))

**Demo:** a wrong value in a kernel structure is followed back to the instruction that wrote it. [Tutorial 4](../tutorial/04-find-a-bug-backwards.md) does it step by step. [Tutorial 5](../tutorial/05-a-program-made-on-the-machine.md) makes a C program on the machine.

### M33: Users

The session began as `me` without a password, and `root` had none either ([ADR-0093](../adr/0093-init-sessions-and-passwords.md)).

- [x] A `root` that is apart: a password, which the first `su` asks for, and without which nobody becomes `root` ([ADR-0125](../adr/0125-users-who-share-a-machine.md))
- [x] Making, changing and removing users and groups, with `useradd` and its kind and with the window Users
- [x] Supplementary groups, which [ADR-0086](../adr/0086-owners-and-modes.md) left out
- [x] A login screen, for a machine that several people use: `login -w`

**Demo:** two users share a machine. Neither reads the files of the other, and neither becomes `root` without its password. [Tutorial 6](../tutorial/06-two-people-one-machine.md) does it.

### The order, and why

| Milestone | Needs |
|-----------|-------|
| M22 Firm ground | |
| M23 Memory, M24 Files, M26 C and text | M22 |
| M25 POSIX | M24, for permissions |
| M27 Desktop of many programs | M23, M25 |
| M32 Ternary floating point | M26 |
| M28 The kit | M27 |
| M29 More than one hart | M23, M24, whose locks it extends |
| M30 Network | M27, whose sockets it extends |
| M31 Seeing inside | |
| M33 Users | M25, and M28 for its windows |

- M22 is first: it repairs what is there.
- M27 needs the shared memory of M23, and descriptors that all can be waited for, of M25.
- M25 comes before M26 because it asks for less, and shows a Terminal on the desktop early.
- A tutorial chapter in `docs/` goes with each milestone, since the system is meant to be taught.

### What is not planned

- **A microkernel.** [ADR-0028](../adr/0028-triune-os-kernel.md) chose a monolithic kernel. Services move out where that isolates a fault a user sees, as the window server does.
- **Programs of other systems as they are.** They are built from source.
- **The whole of POSIX at once.** The share that os-test measures says where we are.

## Beyond

- A native ternary text encoding
- Vector fonts
- An FPGA implementation, emulating trits in binary logic
