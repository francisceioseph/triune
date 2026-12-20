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

Candidates for after M20. The terminal versions of `files`, `edit`, `calc` and `snake` exist today. The first to write are marked.

| Program | Does | Status |
|---------|------|--------|
| **The desktop** | | |
| Workspace | Browses files and starts programs, with the Dock | `workspace` (M17, M19) |
| Terminal | Runs `sh` in a window, so the desktop no longer needs the host's terminal | **first** |
| Edit | Edits text | `edit`, and in `workspace` (M19) |
| Calc | Calculates in decimal, balanced ternary and heptavintimal | `calc`, and in `workspace` (M18) |
| Preferences | Sets colors, the background and the clock | idea |
| Monitor | Shows processes and memory | idea |
| **Ternary** | | |
| Trit Inspector | Shows a number in decimal, balanced ternary and heptavintimal; a click on a trit changes it | `trits`, and in `workspace` (M18) |
| Librarian | Searches and reads the specification and the teaching material inside Triune OS | **first** |
| Logic Lab | Connects ternary gates and shows their truth tables | idea |
| TISA Explorer | Assembles an instruction, shows its encoding, and runs it step by step | idea |
| **Play** | | |
| Paint | Draws pictures with the mouse, and keeps them in PPM | `paint`, and in `workspace` (M20) |
| Icon Builder | Draws icons as ternary masks | idea |
| Mandelbrot | Explores the set in fixed point | idea |
| Games | `snake`, and others | `snake`, to move to pixels |

Mail and a web browser need a network, which the platform does not have. An interface builder needs a mature kit.

### Later

- A window server in its own process, with IPC between it and the programs
- Vector fonts, which want floating point or careful fixed point

## M21: Software we did not write

The goal is that existing C programs and shell scripts run on Triune OS, not that it covers all of POSIX: each program chosen decides what is added, and [os/posix.md](../../os/posix.md) tracks it.

- [x] `sh`: scripts in files, functions, `case`, `$(…)`, arithmetic, here-documents and descriptors ([ADR-0071](../adr/0071-shell-scripts.md))
- [x] [zForth](../../os/ports/zforth/PORT.md), a small Forth, built from its own source, and what it needs of the C library and the preprocessor ([ADR-0072](../adr/0072-programs-from-elsewhere.md), [ADR-0073](../adr/0073-c-for-ported-programs.md))
- [x] [kilo](../../os/ports/kilo/PORT.md), an editor for the terminal, in the same way, with one line changed
- [x] What scripts from elsewhere still missed: `/dev/null`, `printf`, and more than 16 arguments ([ADR-0074](../adr/0074-null-device-and-longer-arguments.md))

**Demo:** a shell script in a file runs a program in zForth and uses its result, and kilo edits the script.

Later, in the same direction:

- Lua, which wants `setjmp` and floating point. Tri-C has no floating point ([spec §11](../../spec/11-c-abi.md)), so it waits for the extension below or for a way to build Lua with integers only.
- A larger editor, in the style of `vi`, with `fcntl`, `select` or `poll`, and job control

Threads, `mmap`, owners and permissions, and sockets wait until a program needs them.

## Beyond

- TObjC: actors and `async`/`await`
- Ternary floating point extension
- A native ternary text encoding
- An FPGA implementation, emulating trits in binary logic
