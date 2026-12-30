# TRIUNE

**A whole computer that counts with −1, 0 and +1: the instruction set, the emulator, the compilers, and a Unix-like system with a desktop.**

<p align="center"><img src="docs/images/desktop.png" width="820" alt="The desktop of Triune OS: a calculator that shows 8766 in trits, over a window that draws the Mandelbrot set"></p>

[Try it](#try-it) · [Specification](spec/README.md) · [Triune OS](os/README.md) · [Tutorials](docs/README.md) · [Why things are so](docs/adr/README.md) · [Roadmap](docs/architecture/roadmap.md)

Almost every computer ever sold counts in base 2. In 1958, a team in Moscow built one that did not: [*Setun*](docs/foundations/03-history.md) used **balanced ternary**, where a digit is −1, 0 or +1. About fifty were made, and then the idea was left behind.

TRIUNE asks what such a machine would be like today, and answers by building it. No screen on this page is a mockup. Each comes from a ternary processor, in an emulator, that runs a ternary kernel, and its windows are drawn with 9-trit pixels by programs compiled for it.

> **Status:** TISA 0.1-draft. It runs, and nothing is stable yet: expect breaking changes until version 1.0. It is a project to learn from, not one to put in production.

## Why three?

<p align="center"><img src="docs/images/negation.svg" width="560" alt="8 is plus, zero, minus. Flip every trit and it is minus 8"></p>

- **No sign bit.** 8 = `0t10T` and −8 = `0tT01`, where `T` is −1. To negate a number, flip each of its *trits*. There is no two's complement, and no number without its opposite.
- **To round is to cut.** Drop the low trits, and what is left is the *nearest* value.
- **A comparison has three answers.** Less, equal and greater are one trit, and one instruction branches three ways on it.
- **Unknown is a value.** True, unknown and false are one trit too, with the logic of Kleene in the instructions.

Donald Knuth called balanced ternary "perhaps the prettiest number system of all". [Start here](docs/foundations/01-balanced-ternary.md) to see why; no knowledge of ternary is needed.

## Try it

You need a stable [Rust](https://www.rust-lang.org/tools/install) toolchain and nothing else: the crates use only Rust's standard library.

```bash
git clone https://github.com/francisceioseph/triune.git
cd triune
cargo run --release -p tos -- run --display
```

This builds the firmware, the kernel and a disk, and opens the desktop in a window. The window needs Linux with X11 or XWayland. Without `--display`, the system runs in your terminal, and that needs no window:

```
/home/me $ ls /bin | wc -l
     95
/home/me $ for f in /bin/ca*; do echo found $f; done
found /bin/calc
found /bin/cat
/home/me $ spin
^C
/home/me $ echo $?
130
/home/me $ exit
```

`exit`, or Ctrl-D on an empty line, stops the machine; on the desktop, *Log Out* does. The disk keeps your files between runs, and `--fresh` makes a new one without them. [os/README.md](os/README.md) tells more, and [os/sh.md](os/sh.md) describes the shell.

<details>
<summary><b>Things to try in the terminal</b></summary>

| Command | What it is |
|---------|------------|
| `edit notes.txt` | a text editor: Alt-S or Ctrl-S saves, Alt-Q or Ctrl-Q quits, Alt-F or Ctrl-F finds, Alt-Z undoes, Shift with the cursor keys selects, and Alt-X, Alt-C and Alt-V cut, copy and paste; changes that are not saved are there the next time |
| `ls /bin \| more` | a pager: space, `b`, `/text`, `q` |
| `calc` | a calculator that shows each result in decimal, balanced ternary and heptavintimal |
| `trits` | a word as its 27 trits: `-`, `0` and `+` change one, and a number can be typed in decimal or base 27 |
| `gallery` | every control of the kit the full-screen programs are made of |
| `snake` | a game: the cursor keys turn the snake |
| `files` | browses folders: Enter opens, letters find a name, and Alt gives commands: Alt-E edits, Alt-R renames, Delete moves to the Bin, Alt-B opens it, Alt-Z undoes, Alt-X, Alt-C and Alt-V move and copy, Alt-N makes a folder, Alt-1 and Alt-2 show columns or a table, Alt-F searches, Alt-I shows what a file is, Alt-Q quits; the mouse clicks too |

</details>

## Look inside

| Change a trit, and see another instruction | Join gates of three values |
|---|---|
| <img src="docs/images/tisa-explorer.png" width="410" alt="TISA Explorer: a program that sums 1 to 10, its registers, and the 27 trits of one instruction"> | <img src="docs/images/logic-lab.png" width="410" alt="Logic Lab by night: a ternary adder, with its wires in the colors of their trits"> |
| **TISA Explorer** runs a program step by step, and shows the 27 trits of each instruction. | **Logic Lab** opens with an adder of three trits. Here 1 + 1 + 0 gives a sum of −1 and a carry of +1. |

| Zoom by a trit at a time | Read the manual where it is used |
|---|---|
| <img src="docs/images/fractal.gif" width="410" alt="Fractal: eight clicks into the Mandelbrot set, each three times nearer"> | <img src="docs/images/librarian.png" width="410" alt="Librarian, with this document open"> |
| **Fractal** draws with ternary real numbers, on three processors at once. Each click is three times nearer: one trit more. | **Librarian** has the whole specification and every decision on the machine's own disk. Here it shows this page. |

There are ten more programs, such as Paint, a file viewer, a monitor of processes, and an Interface Builder that makes new ones without a compiler.

## What is in the box

| Layer | Name | What it is |
|-------|------|------------|
| Architecture | **TISA** | A normative [specification](spec/README.md): data types, registers, instructions, memory, privileges, devices. |
| Emulator | **TVM** | [TISA in software](tvm/README.md), with several processors, a disk, a screen and a network card. |
| Toolchain | **TAS, TLD, tricc** | An [assembler](tas/README.md), a [linker](tld/README.md), and a [compiler](tricc/README.md) of Tri-C, C for a ternary machine. |
| Language | **TObjC** | [Triune Objective-C](tobjc/README.md): objects, closures, errors, `async`, and control flow with three ways. |
| System | **Triune OS** | [A Unix-like system](os/README.md): processes, threads, shared libraries, a file system with a journal, TCP/IP, users, a shell and a window server. |
| Debugger | **tdb** | [A debugger](tdb/README.md) that takes the whole machine back in time. |

Three pieces that we like:

**A language where a comparison has three branches.** In TObjC, `<=>` gives a trit, and `branch` takes one of three ways, which the machine does in one instruction:

```
branch (a <=> b) {
    case -1: less();
    case 0:  same();
    case 1:  more();
}
```

**A debugger that answers "who did this?"** A run repeats exactly, so `tdb` can go back to the moment when a value changed. In [this tutorial](docs/tutorial/04-find-a-bug-backwards.md) it finds a bug in the kernel, 39 million events before it shows:

```
(tdb) who harts[0].thread->proc->pgid
harts[0].thread->proc->pgid: 2 becomes 0
event 1076868, hart 0, kernel, for login (process 2)
kexec+756 at exec.c:271
   271      p->name[16] = 0;  /* it ends */
```

**Real numbers in base 3.** The machine has [instructions for them](spec/13-ternary-reals.md); the binary ones of IEEE 754 are done in software. This is what is left when `sums` adds 0.1 ten thousand times. The ternary types are wider, since 27 trits hold as much as 43 bits, and that explains most of the difference:

| Type | Sum | Error |
|------|-----|-------|
| `float`, 32 bits | 999.9029 | −0.097 |
| `__tfloat`, 27 trits | 1000.0001254 | 0.000125 |
| `double`, 64 bits | 1000.0000000001588 | 1.6 × 10⁻¹⁰ |
| `__tdouble`, 54 trits | 1000.000000000000000444 | 4.4 × 10⁻¹⁶ |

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

Every design choice has a record of why it was made, with what else was considered: there are [more than a hundred](docs/adr/README.md).

<details>
<summary><b>Repository layout</b></summary>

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

</details>

**Normative vs. informative:** text under `spec/` defines TISA; an implementation that contradicts it is wrong. Everything under `docs/` explains, motivates and teaches, but does not define. See [spec/README.md](spec/README.md) for the conventions.

## Roadmap

The milestones are done, but for a run of a public POSIX test suite. The [roadmap](docs/architecture/roadmap.md) has the details.

<details>
<summary><b>The milestones, one by one</b></summary>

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
| M25–M26 | POSIX by measure: job control, pseudo-terminals, the shell that scripts expect, `awk`, `sed` and `make`; the rest of C11, binary floating point and UTF-8; Lua from its own source, and [the share of a public suite for POSIX.1-2024](os/posix.md#tests) that passes |
| M27–M28 | a window server, a process for each program, a pasteboard; bundles, services, documents, Preferences and Interface Builder |
| M29–M30 | several harts, threads, tasks and actors; a network card, TCP/IP, DNS and HTTP |
| M31 | seeing inside: a debugger that goes back in time, traces, TISA Explorer, Logic Lab, and the assembler, the linker and a C compiler on the machine itself |
| M32 | real numbers in balanced ternary, with instructions and types of their own |
| M33 | users who share a machine: a password for `root`, groups, and a login screen |

</details>

## Contributing

Ideas, corrections and design arguments are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md), especially the section on proposing changes to the specification, and run `python3 scripts/check.py` before opening a pull request. AI agents should also follow [AGENTS.md](AGENTS.md).

## License

The specification and documentation are licensed under [Creative Commons Attribution 4.0 International (CC BY 4.0)](LICENSE-CC-BY-4.0). Source code (the Rust crates, the firmware, Triune OS, TObjC and the scripts) is licensed under either the [MIT license](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option. The font of the desktop, Noto Sans, is under the [SIL Open Font License](os/fonts/OFL.txt). See [LICENSE](LICENSE) for which files fall under which license ([ADR-0011](docs/adr/0011-rust-monorepo-and-code-license.md)).
