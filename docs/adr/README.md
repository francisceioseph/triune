# Architecture Decision Records

Each ADR records **one** design decision: the context, the choice, the alternatives and the consequences. Together they form the "why" behind the specification.

Rules:

- ADRs are numbered sequentially and never renumbered.
- An accepted ADR is not edited to change its decision. Write a new ADR that supersedes it.
- Copy [0000-template.md](0000-template.md) to start a new one.

| ADR | Title | Status |
|-----|-------|--------|
| [0001](0001-balanced-ternary.md) | Use balanced ternary as the number system | Accepted |
| [0002](0002-tryte-and-word-size.md) | Use a 9-trit tryte and a 27-trit word | Accepted |
| [0003](0003-posix-and-binary-interop.md) | Reach POSIX through a Binary-in-Ternary storage model | Accepted |
| [0004](0004-emulator-value-representation.md) | Represent ternary values as binary integers inside TVM | Accepted |
| [0005](0005-opcode-map-and-strict-decoding.md) | Use a symmetric opcode map and strict decoding | Accepted |
| [0006](0006-division-rounding-modes.md) | Provide three division rounding modes, selected by the fn field | Accepted |
| [0007](0007-signed-shift-amount.md) | Use one shift instruction with a signed amount | Accepted |
| [0008](0008-octet-per-tryte-binary-storage.md) | Store binary data in memory as one octet per tryte | Accepted |
| [0009](0009-width-free-binary-operations.md) | Define binary logic and shifts on integers, without a bit width | Accepted |
| [0010](0010-64-bit-values-as-32-bit-pairs.md) | Hold 64-bit binary values as pairs of 32-bit halves | Accepted |
| [0011](0011-rust-monorepo-and-code-license.md) | Implement TVM and TAS in Rust, in this repository, under MIT OR Apache-2.0 | Accepted |
| [0012](0012-access-fault-exceptions.md) | Raise access faults for addresses with no memory behind them | Accepted |
| [0013](0013-minimal-tvm-environment.md) | Define a minimal TVM environment for programs without an OS | Accepted |
| [0014](0014-assembly-language.md) | Define a GNU-style assembly language with instruction-relative branch offsets | Accepted |
| [0015](0015-c-data-model.md) | Use an LP64 data model with unsigned `char` and natural alignment for C | Accepted (`size_t` rule superseded by [0050](0050-32-bit-sizes.md)) |
| [0016](0016-c-calling-convention.md) | Adopt the draft register roles as the C calling convention | Accepted |
| [0017](0017-object-format.md) | Define a TRIUNE object format and link into program images | Accepted |
| [0018](0018-tricc-compiler.md) | Write the Tri-C compiler, tricc, in Rust, starting from a subset of C | Accepted |
| [0019](0019-tri-c-ternary-operators.md) | Give Tri-C's ternary types the C operators and `0t`/`0h` literals | Accepted (mixing rule superseded by [0049](0049-binary-values-become-words.md)) |
| [0020](0020-assembly-sections-and-expressions.md) | Add sections, expressions, constants, macros and inclusion to the assembly language | Accepted |
| [0021](0021-text-objects-and-fixed-layout.md) | Write objects as text and link them with a fixed layout | Accepted |
| [0022](0022-tricc-design.md) | Build tricc as an SSA compiler driver with a hand-written runtime, variadic functions included | Accepted |
| [0023](0023-privileged-architecture.md) | Define three privilege modes, control registers and traps on the RISC-V model, with ternary fields | Accepted |
| [0024](0024-virtual-memory-and-atomics.md) | Translate addresses through three levels of page tables of 2187-tryte pages, and add LR/SC | Accepted |
| [0025](0025-full-platform-and-firmware.md) | Define a full TVM platform with a console, a timer, a power device and firmware in TAS | Accepted |
| [0026](0026-interrupt-controller-and-disk.md) | Add an interrupt controller, console interrupts and a disk with DMA to the full platform | Accepted |
| [0027](0027-executable-format.md) | Store programs for Triune OS as binary executables of tryte pairs, with text and data on separate pages | Accepted |
| [0028](0028-triune-os-kernel.md) | Build Triune OS as a monolithic kernel in Tri-C, with Linux system call numbers and a split address space | Accepted |
| [0029](0029-triune-os-file-system.md) | Give Triune OS a file system of words, in the style of MINIX and Unix v6, with blocks of one page | Accepted; the inode format superseded by ADR-0044 |
| [0030](0030-triune-objective-c.md) | Add Triune Objective-C, compiled to Tri-C, as milestone M5, starting from a small core | Accepted |
| [0031](0031-tobjc-runtime-abi.md) | Lay out TObjC objects and classes as C structures, and send messages through trampolines in TAS | Accepted |
| [0032](0032-tobjc-modules-and-types.md) | Share TObjC modules through text interfaces, and add extensions, protocols and non-null types at compile time | Accepted |
| [0033](0033-tobjc-userland.md) | Write Triune OS's userland in TObjC, over a system layer of classes, once ARC and the Foundation exist | Accepted |
| [0034](0034-tobjc-arc.md) | Count TObjC references in the compiler, with owned results and no autorelease pools | Accepted |
| [0035](0035-tobjc-ternary-control-and-foundation.md) | Add ternary control flow to TObjC, write its Foundation in TObjC, and make only the collections generic | Accepted |
| [0036](0036-tobjc-system-layer.md) | Give TObjC programs a system layer of classes, report errors through `TOError.last()`, and move the utilities one group at a time | Accepted; section 2 superseded by ADR-0037 |
| [0037](0037-tobjc-errors-and-defer.md) | Throw `TOError` objects through a slot of the runtime, mark each throwing call with `try` at the start of a statement, and run `defer` blocks on every exit | Accepted |
| [0038](0038-tobjc-string-interpolation.md) | Interpolate values into string literals with `\( … )`, described by the runtime | Accepted |
| [0039](0039-tobjc-processes-and-the-shell.md) | Give the system layer processes, pipes and redirection, and write `sh` in TObjC | Accepted |
| [0040](0040-sections-collection-and-method-pruning.md) | Give each function its own section, let the linker drop unreachable sections, and leave out methods no selector reaches | Accepted |
| [0041](0041-environment.md) | Pass an environment through `execve`, above `argv` on the stack, as Linux does | Accepted (limits superseded by [0074](0074-null-device-and-longer-arguments.md)) |
| [0042](0042-file-calls-and-utilities.md) | Add `renameat`, `linkat`, `faccessat` and `ftruncate`, and the utilities that use them | Accepted |
| [0043](0043-shell-language.md) | Give the shell variables, expansion, `&&` and `\|\|`, and `if`, `while` and `for`, as POSIX defines them | Accepted |
| [0044](0044-clock-and-time.md) | Add a real-time clock to the full platform, give `TIME` a nominal frequency, and keep the time of each file's last change | Accepted |
| [0045](0045-signals-and-process-groups.md) | Deliver signals to handlers on the user's stack, group processes, and let Ctrl-C signal the foreground group | Accepted |
| [0046](0046-console-size-and-real-time.md) | Show the terminal's size in two console registers, and let TVM follow the host's clock in a real-time mode | Accepted |
| [0047](0047-termios.md) | Give the console a line discipline that follows `termios`, with Linux's layout and numbers | Accepted |
| [0048](0048-tui-library.md) | Write full-screen programs over a TObjC library that diffs the screen, decodes keys, and runs views in an application's loop | Accepted |
| [0049](0049-binary-values-become-words.md) | Let a binary value of at most 32 bits become a `__tword` without a cast | Accepted |
| [0050](0050-32-bit-sizes.md) | Make `size_t` and `ptrdiff_t` 32 bits wide | Accepted |
| [0051](0051-tobjc-small-fixes.md) | Allow `try` in a branch of `?:`, follow C element types, give functions C names of their own, and make initializers public | Accepted |
| [0052](0052-tobjc-closures.md) | Closures in TObjC, which capture by value | Accepted |
| [0053](0053-faster-tobjc-runtime.md) | Find methods and count references in a few instructions | Accepted |
| [0054](0054-tui-kit.md) | Grow `TUI` into a kit in the style of NeXTSTEP: nested views, windows, a chain of responders, controls with closures, and the mouse | Accepted |
| [0055](0055-screen-pointer-blitter.md) | Add a screen with a blitter and a pointer to the full platform, and show them in a window drawn over X11 | Accepted (screen size superseded by [0061](0061-a-larger-screen.md)) |
| [0056](0056-basic-blocks.md) | Run decoded basic blocks in TVM, and keep the single step as the definition | Accepted |
| [0057](0057-jit-compiler.md) | Put off a compiler of hot blocks to x86-64 machine code in TVM, and keep its design | Accepted |
| [0058](0058-kit-over-pixels.md) | Draw the kit of `TUI` in pixels too, through a drawing context, and repaint only what changed | Accepted (font superseded by [0063](0063-smooth-letters-and-icons.md)) |
| [0059](0059-look-of-the-kit.md) | Give the kit in pixels the design tokens of Ant Design, and add a table, tabs and a choice from a list | Superseded by [0064](0064-day-night-and-depth.md) |
| [0060](0060-choices-between-constants.md) | Let a choice between constants become a ternary value without a cast | Accepted |
| [0061](0061-a-larger-screen.md) | Make TVM's screen 1024 × 768 pixels | Accepted |
| [0062](0062-the-workspace.md) | Give Triune OS a Workspace, with a menu, a Dock and windows that float | Accepted (Log Out superseded by [0067](0067-log-out-ends-the-session.md)) |
| [0063](0063-smooth-letters-and-icons.md) | Draw letters and icons with five levels of edge, and take the letters from Noto Sans | Accepted |
| [0064](0064-day-night-and-depth.md) | Give the kit in pixels a look of its own: depth as a trit, one accent, day and night | Accepted |
| [0065](0065-alt-commands.md) | Give commands the key Alt, and letters alone to typing and finding | Accepted |
| [0066](0066-views-from-descriptions.md) | Describe a window by what it shows, and let the library change the views | Accepted |
| [0067](0067-log-out-ends-the-session.md) | Let Log Out end the session that `tos run --display` starts | Accepted |
| [0068](0068-undo-and-the-bin.md) | Let changes of files be undone, and keep what is deleted in a Bin | Accepted |
| [0069](0069-files-as-a-scene.md) | Describe the window of Files, with a toolbar, a shelf and an Inspector | Accepted |
| [0070](0070-one-editor-that-keeps-changes.md) | Use one editor in the terminal and on the screen, and keep changes that were not saved | Accepted |
| [0071](0071-shell-scripts.md) | Run scripts with the shell, with functions, `case`, `$(…)` and arithmetic | Accepted |
| [0072](0072-programs-from-elsewhere.md) | Keep programs written for other systems in `os/ports/`, as they came | Accepted |
| [0073](0073-c-for-ported-programs.md) | Add to Tri-C and its library what ported programs need | Accepted |
| [0074](0074-null-device-and-longer-arguments.md) | Add `/dev/null`, let `execve` take 8192 octets of arguments, and write `printf` | Accepted |
| [0075](0075-pictures-in-windows.md) | Draw pictures of pixels in windows, and paint again only what changed in them | Accepted |
| [0076](0076-pictures-in-ppm-files.md) | Keep pictures in PPM files, a channel to an octet | Accepted |
| [0077](0077-errors-instead-of-panics.md) | Answer with errors where the kernel stopped the machine or cut a name, and make the system disk larger | Accepted |
| [0078](0078-writes-that-lose-nothing.md) | Append at the end, say what a write that stops has written, and give files holes | Accepted |
| [0079](0079-faults-are-signals.md) | Make a fault a signal that a program may catch | Accepted |
| [0080](0080-pages-when-touched.md) | Give memory when it is touched, copy it when it is written, and promise it before | Accepted |
| [0081](0081-growing-stack.md) | Let the stack grow, and give signal handlers a stack of their own | Accepted |
| [0082](0082-mapped-memory-and-spawn.md) | Map files and shared memory, and start programs without copying the process | Accepted |
| [0083](0083-shared-libraries.md) | Share libraries at fixed addresses | Accepted |
| [0084](0084-a-journal.md) | Write every change of the disk through a journal, many calls at a time | Accepted |
| [0085](0085-names-links-and-times.md) | Keep longer names, larger files, symbolic links and three times | Accepted |
| [0086](0086-owners-and-modes.md) | Give files owners, groups and modes, and the session a user of its own | Accepted |
| [0087](0087-a-disk-that-takes-time.md) | Let the disk take time, and one process hold the kernel meanwhile | Accepted |
| [0088](0088-sessions-and-job-control.md) | Sessions, job control, and calls that start again | Accepted |
| [0089](0089-pseudo-terminals-and-terminal.md) | Pseudo-terminals, and Terminal | Accepted |
| [0090](0090-descriptors.md) | Descriptors: directories, calls that do not wait, and `select` | Accepted |
| [0091](0091-the-shell-that-scripts-expect.md) | The shell that scripts expect | Accepted |
| [0092](0092-utilities-regex-and-processes.md) | Utilities, regular expressions, and how ps learns of processes | Accepted |
| [0093](0093-init-sessions-and-passwords.md) | init, sessions and passwords | Accepted |
| [0094](0094-the-rest-of-c.md) | Give Tri-C unions, bit-fields, designated initializers, compound literals and a checked `const` | Accepted |
| [0095](0095-floating-point-in-software.md) | Give Tri-C the binary floating point of IEEE 754, in software | Accepted |
| [0096](0096-text-is-utf-8.md) | Text is UTF-8, from the console to the kit | Accepted |
| [0097](0097-awk.md) | Write our own `awk`, in TObjC, as a walk over the tree of the program | Accepted |
| [0098](0098-local-sockets.md) | Join programs with local sockets, two pipes to a connection | Accepted |
| [0099](0099-window-server.md) | Give the screen to a window server, which joins the lists of its programs | Accepted |
| [0100](0100-pasteboard-and-dragging.md) | Keep the pasteboard in a file, and pass what is dragged through the server | Accepted |
| [0101](0101-tobjc-unless-critical.md) | Write programs in TObjC unless they are critical | Accepted |
| [0102](0102-ternary-real-numbers.md) | Write a real number as one balanced integer, with the exponent on top | Accepted |
| [0103](0103-registers-and-instructions-for-real-numbers.md) | Give real numbers 27 registers of a doubleword, and thirteen instructions | Accepted |
| [0104](0104-ternary-real-types.md) | Add `__tfloat` and `__tdouble` to Tri-C and TObjC | Accepted |
| [0105](0105-windows-put-away-and-programs-that-hang.md) | Let the Dock keep windows and end programs, through the window server | Accepted |
| [0106](0106-programs-as-bundles-and-preferences.md) | Keep a program with its icon and its file types in a folder, and choices in files by subject | Accepted |
| [0107](0107-documents.md) | Give the kit documents, which lose nothing | Accepted |
| [0108](0108-services.md) | Let commands and programs serve the text that is selected in any other | Accepted |
| [0109](0109-keys-and-names.md) | Reach every control by keyboard, and say in text what the screen shows | Accepted |
| [0110](0110-names-that-hide-what-is-released.md) | Refuse a variable that hides one still to be released | Accepted |
| [0111](0111-windows-as-texts.md) | Keep a window of Interface Builder as a text that is a program, with actions for the shell | Accepted |
| [0112](0112-harts-that-take-turns.md) | Give the platform up to nine harts, which TVM runs in turns | Accepted |
| [0113](0113-one-lock-and-a-fair-scheduler.md) | One lock for the kernel, and a scheduler that is fair | Accepted |
| [0114](0114-threads.md) | Threads share a process, and wait on words | Accepted |
| [0115](0115-tasks-and-actors.md) | Tasks end with their scope, and actors run one method at a time | Accepted |
| [0116](0116-network-card-and-cable.md) | A network card, and machines joined by a folder | Accepted |
| [0117](0117-the-network-in-the-kernel.md) | IP, UDP and TCP in the kernel, behind the sockets of POSIX | Accepted |
| [0118](0118-names-and-pages.md) | Ask for names with DNS, and for pages with HTTP/1.1 | Accepted |
| [0119](0119-names-and-lines-for-a-debugger.md) | Names and lines for a debugger, in a map beside the program | Accepted |
| [0120](0120-a-debugger-that-goes-back.md) | A debugger outside the machine that goes back in time | Accepted |
| [0121](0121-traces-counters-and-samples.md) | Traces, counters and samples of processes | Accepted |
| [0122](0122-tisa-explorer-and-logic-lab.md) | TISA Explorer and Logic Lab | Accepted |
| [0123](0123-assembler-and-linker-on-triune-os.md) | An assembler and a linker on Triune OS | Accepted |
| [0124](0124-a-small-c-on-triune-os.md) | A compiler of a small C on Triune OS | Accepted |
| [0125](0125-users-who-share-a-machine.md) | Users who share a machine | Accepted |
| [0126](0126-posix-by-the-edition-of-2024.md) | Measure POSIX by the edition of 2024, with os-test | Accepted |
