# TRIUNE

**A balanced-ternary computer architecture, virtual machine and operating system: specified in the open, built from first principles.**

> **Status:** TISA 0.1-draft. The specification, the emulator, the toolchain and a Unix-like system that boots to a shell all work: the milestones of the [roadmap](docs/architecture/roadmap.md) are done, but for a run of a public POSIX test suite and a port of Lua. Nothing is stable yet; expect breaking changes until version 1.0.

---

## What is TRIUNE?

Almost every computer ever sold counts in base 2. TRIUNE counts in **balanced ternary**: every digit (a *trit*) takes one of three values: **−1, 0, +1**.

Balanced ternary is not a curiosity. It has properties binary lacks:

- **No sign bit.** Negative numbers are native. Negating a number means flipping each trit, with no two's complement and no asymmetric range.
- **Rounding is truncation.** Dropping low-order trits rounds to the *nearest* value, not toward zero or toward −∞.
- **Comparisons have three outcomes.** A single comparison yields *less / equal / greater*, which maps directly to a three-way branch.
- **Three-valued logic.** True / unknown / false (Kleene logic) is built into the hardware.

The Soviet *Setun* (1958) proved a balanced-ternary machine could be practical. TRIUNE asks what one would look like today, with virtual memory, a C compiler and a POSIX-style operating system.

The project has five parts, layered on top of one another:

| Layer | Name | What it is |
|-------|------|------------|
| Architecture | **TISA**, the TRIUNE Instruction Set Architecture | The normative specification: data types, registers, instructions, memory, privilege model and platform. |
| Emulator | **TVM**, the TRIUNE Virtual Machine | A software implementation of TISA and its full platform: console, timer, disk, real-time clock. |
| Toolchain | **TAS / TLD / tricc** | The assembler, the linker, and the compiler of Tri-C, C for a ternary machine. |
| Language | **TObjC**, Triune Objective-C | An object-oriented language with ARC, errors and ternary control flow, compiled to Tri-C. |
| System | **Triune OS** | A Unix-like, POSIX-oriented operating system for TVM: kernel and C library in Tri-C, shell and utilities in TObjC. |

## Quick start

You need a stable [Rust](https://www.rust-lang.org/tools/install) toolchain; the crates use only Rust's standard library. From the repository's root:

```bash
cargo run --release -p tos -- run
```

`tos run` builds the firmware, the kernel and a disk image into `os/build/`, then boots Triune OS on TVM with the console in your terminal. A short session:

```
/home/me $ ls /bin | wc -l
     95
/home/me $ for f in /bin/ca*; do echo found $f; done
found /bin/calc
found /bin/cat
/home/me $ date
Mon Dec 28 20:04:32 UTC 2026
/home/me $ spin
^C
/home/me $ echo $?
130
/home/me $ exit
```

`spin` loops until Ctrl-C interrupts it; the shell goes on. The shell edits its line: the cursor keys, a history with Up and Down, and Tab to complete names. Full-screen programs fill the terminal:

| Command | What it is |
|---------|------------|
| `edit notes.txt` | a text editor: Alt-S or Ctrl-S saves, Alt-Q or Ctrl-Q quits, Alt-F or Ctrl-F finds, Alt-Z undoes, Shift with the cursor keys selects, and Alt-X, Alt-C and Alt-V cut, copy and paste; changes that are not saved are there the next time |
| `ls /bin \| more` | a pager: space, `b`, `/text`, `q` |
| `calc` | a calculator that shows each result in decimal, balanced ternary and heptavintimal |
| `trits` | a word as its 27 trits: `-`, `0` and `+` change one, and a number can be typed in decimal or base 27 |
| `gallery` | every control of the kit the full-screen programs are made of |
| `snake` | a game: the cursor keys turn the snake |
| `files` | browses folders: Enter opens, letters find a name, and Alt gives commands: Alt-E edits, Alt-R renames, Delete moves to the Bin, Alt-B opens it, Alt-Z undoes, Alt-X, Alt-C and Alt-V move and copy, Alt-N makes a folder, Alt-1 and Alt-2 show columns or a table, Alt-F searches, Alt-I shows what a file is, Alt-Q quits; the mouse clicks too |

`tos run --display` also shows the machine's screen in a window, on Linux with X11 or XWayland: the keys typed in the window reach the console, and its mouse reaches the pointer. There `workspace`, where the session starts, is a desktop. A Dock opens the browser of folders, the editor, the calculator, the Trit Inspector, the gallery of controls, Paint, which draws pictures with the mouse and keeps them in PPM files that the host opens too, and Terminal, the shell in a window; its first tile goes between day and night, and a menu shows what the window in front can do. Log Out stops the machine and closes the window; `--shell` starts in the shell instead, and Log Out then goes back to it. A disk from an earlier version lacks what came after it, such as `/dev/null` and `printf`: use `--fresh` once, which makes a new disk without your files.

`exit`, or Ctrl-D on an empty line, stops the machine. The disk keeps what you write between runs; `tos run --fresh` builds a new one. [os/README.md](os/README.md) tells more, and [os/sh.md](os/sh.md) describes the shell.

## TISA at a glance

| Parameter | Value | Rationale |
|-----------|-------|-----------|
| Number system | Balanced ternary {T, 0, 1} | [ADR-0001](docs/adr/0001-balanced-ternary.md) |
| Tryte | 9 trits, range ±9 841 | [ADR-0002](docs/adr/0002-tryte-and-word-size.md) |
| Word | 27 trits = 3 trytes, range ±3 812 798 742 493 | [ADR-0002](docs/adr/0002-tryte-and-word-size.md) |
| Addressing | Tryte-addressable, 27-trit addresses | [spec/03](spec/03-memory-model.md) |
| Registers | 27 general-purpose (3-trit register field), `r0` hard-wired to zero | [spec/02](spec/02-programmer-model.md) |
| Instructions | Fixed length, one word (27 trits) | [spec/04](spec/04-instruction-encoding.md) |
| C / POSIX strategy | Binary-in-Ternary storage model | [ADR-0003](docs/adr/0003-posix-and-binary-interop.md) |

*(T is the conventional symbol for the trit value −1.)*

## Repository layout

```
triune/
├── spec/                  Normative specification of TISA (the "law")
├── docs/
│   ├── foundations/       Teaching material: balanced ternary, ternary logic, history
│   ├── architecture/      Non-normative system overview and roadmap
│   ├── adr/               Architecture Decision Records: why things are the way they are
│   └── glossary.md
├── tisa/                  Rust: the architecture as a library (encoding, semantics)
├── tvm/                   Rust: the TVM emulator and its command
├── tas/                   Rust: the TAS assembler and disassembler
├── tld/                   Rust: the TLD linker
├── tricc/                 Rust: the tricc compiler for Tri-C, with its runtime and headers
├── tref/                  Rust: a trit-by-trit reference model, the test oracle for TVM
├── tdb/                   Rust: a debugger for Triune OS that goes back in time
├── tdisplay/              Rust: a window for TVM's screen, over the X11 protocol, with only std
├── conformance/           Self-checking assembly programs for every base instruction
├── firmware/              The firmware of the full platform, in TAS, and example kernels
├── os/                    Triune OS: kernel and C library in Tri-C, shell and utilities in TObjC; tos builds and runs it
├── tobjc/                 Triune Objective-C: language, compiler to Tri-C and runtime
├── scripts/check.py       Checks numeric examples and links (run before committing)
├── AGENTS.md              Rules for AI agents working in this repository
├── CONTRIBUTING.md
├── CHANGELOG.md
├── LICENSE              Which license covers which files
└── LICENSE-*            CC BY 4.0 (documents); MIT and Apache-2.0 (code)
```

**Normative vs. informative:** text under `spec/` defines TISA; an implementation that contradicts it is wrong. Everything under `docs/` explains, motivates and teaches, but does not define. See [spec/README.md](spec/README.md) for the conventions.

## Where to start

New to ternary computing? Read in this order:

1. [Balanced ternary arithmetic](docs/foundations/01-balanced-ternary.md): counting, converting, adding and multiplying with three digits.
2. [Ternary logic](docs/foundations/02-ternary-logic.md): Kleene logic and tritwise operators.
3. [A short history of ternary computers](docs/foundations/03-history.md): Fowler, Setun, TERNAC.
4. [System overview](docs/architecture/overview.md): how TISA, TVM, the toolchain and Triune OS fit together.
5. The [specification](spec/README.md) itself.
6. [TAS](tas/README.md) and [TVM](tvm/README.md): assemble and run programs, such as `tas/examples/fib.s`.
7. [Triune OS](os/README.md): boot a Unix-like system to a shell prompt with `tos run`.
8. The [tutorials](docs/README.md): a program with a window, work for three harts, two machines on a network, a debugger that goes back in time, a program made on the machine, and two people who share one.

## Roadmap

See [docs/architecture/roadmap.md](docs/architecture/roadmap.md). In short:

| Milestones | Done |
|------------|------|
| M0–M2 | the foundations; TVM, TAS and the reference model; binary interoperability, TLD and the Tri-C compiler |
| M3–M4 | the privileged architecture and the full platform; Triune OS boots to a shell |
| M5–M9 | Triune Objective-C, the userland and the shell rewritten in it, errors, smaller programs |
| M10 | POSIX: the environment, file calls and utilities, a shell with variables and control flow, clocks, signals and Ctrl-C |
| M11 | the terminal: `termios`, a text user interface, `edit`, `calc` and `snake` |
| M12 | the languages: fewer casts and clearer errors, closures, a faster runtime, programs 28% smaller |
| M13 | a user-interface kit in the style of NeXTSTEP: windows, a chain of responders, controls with closures, the mouse, and `files` |
| M14 | a screen with a blitter and a pointer, shown in a window over X11, and `paint` |
| M15 | the user-interface kit in pixels, with a font of its own, and `desk`, whose windows move and overlap |
| M16 | the look of the kit in pixels, from the design tokens of Ant Design, with tables, tabs and selects, and `gallery` |
| M17 | the Workspace: a screen of 1024 × 768, a menu, a Dock, and a file viewer in columns where the mouse moves files |
| M18 | a design of its own, by day and by night: smooth letters, commands with Alt, windows described by what they show, the Calculator written that way and the Trit Inspector |
| M19 | Files anew, with Undo, a Bin, a shelf and an Inspector, and Edit on the screen, which keeps what was not saved |
| M20 | Paint as a window of the Workspace, with pictures kept in PPM |
| M21 | software we did not write: shell scripts, zForth and the editor kilo |
| M22–M24 | firm ground: faults that end one program and not the machine, memory given when it is used, shared libraries, a file system with a journal, owners and modes |
| M25–M26 | POSIX by measure: job control, pseudo-terminals, the shell that scripts expect, `awk`, `sed` and `make`; the rest of C11, binary floating point and UTF-8 |
| M27–M28 | a window server, a process for each program, a pasteboard; bundles, services, documents, Preferences and Interface Builder |
| M29–M30 | several harts, threads, tasks and actors; a network card, TCP/IP, DNS and HTTP |
| M31 | seeing inside: a debugger that goes back in time, traces, TISA Explorer, Logic Lab, and the assembler, the linker and a C compiler on the machine itself |
| M32 | real numbers in balanced ternary, with instructions and types of their own |
| M33 | users who share a machine: a password for `root`, groups, and a login screen |

## Contributing

Ideas, corrections and design arguments are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md), especially the section on proposing changes to the specification, and run `python3 scripts/check.py` before opening a pull request. AI agents should also follow [AGENTS.md](AGENTS.md).

## License

The specification and documentation are licensed under [Creative Commons Attribution 4.0 International (CC BY 4.0)](LICENSE-CC-BY-4.0). Source code (the Rust crates, the firmware, Triune OS, TObjC and the scripts) is licensed under either the [MIT license](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option. The font of the desktop, Noto Sans, is under the [SIL Open Font License](os/fonts/OFL.txt). See [LICENSE](LICENSE) for which files fall under which license ([ADR-0011](docs/adr/0011-rust-monorepo-and-code-license.md)).
