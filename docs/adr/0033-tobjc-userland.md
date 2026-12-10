# ADR-0033: Write Triune OS's userland in TObjC, over a system layer of classes, once ARC and the Foundation exist

- **Status:** Accepted
- **Date:** 2026-12-10
- **Affects:** `os/user/`, `tobjc/`, `tos`, the roadmap

## Context

Milestone M5 ([ADR-0030](0030-triune-objective-c.md)) makes Triune Objective-C (TObjC) a language for Triune OS programs. Two demos use it, `zoo` and `shapes`. Every other program of `os/user/bin/` is in Tri-C. The goal is for TObjC to be the usual language of the system's programs, so that the OS shows an object-oriented language running on a ternary machine, end to end.

Several things stand in the way today:

- **Memory.** Reference counts are manual until phase F4 (ARC). A real utility written that way either leaks or frees too early.
- **Classes.** The Foundation has only `TOObject` and `TOString`. Collections and numbers arrive in phase F5.
- **The system.** TObjC reaches files, directories, arguments and errors only through C calls (`cimport`). Programs would read as C with another syntax.
- **Size.** There is no dynamic linking: every executable carries `libtobjc` and the Foundation.

  | Program | Language | Executable, in octets |
  |---------|----------|-----------------------|
  | `true` | Tri-C | 25 752 |
  | `ls` | Tri-C | 28 588 |
  | `sh` | Tri-C | 33 876 |
  | `zoo` | TObjC | 42 368 |
  | `shapes` | TObjC | 42 910 |

  The executables were built by `tos::program` on 2026-12-10. A TObjC program costs about 14 000 octets more than a small C utility.
- **Stability.** [tobjc/language.md](../../tobjc/language.md) is still a Draft. Each change to it touches every program written in it.
- **Tests.** Every program on the system disk is built for each boot test, and the OS tests already take about 30 s in a debug build.

## Decision

### What is written in TObjC, and what stays in C

| Part | Language | Why |
|------|----------|-----|
| Kernel | Tri-C | [ADR-0028](0028-triune-os-kernel.md); it runs without a user runtime |
| C library, `crt0.s`, `sys.s` | Tri-C, TAS | `libtobjc` itself is built on them |
| `libtobjc` | Tri-C, TAS | [ADR-0031](0031-tobjc-runtime-abi.md) |
| `init` | Tri-C | the first process; it must work when everything else fails |
| `sh` | Tri-C, until TObjC has `throws` and the system layer has `fork`, `exec` and `wait` | the boot tests depend on it; an ADR of its own decides its move |
| Utilities and new programs of `os/user/bin/` | **TObjC** | the goal of this ADR |
| Shared code of those programs | **TObjC**, library modules of `os/user/lib/to/` | [ADR-0032](0032-tobjc-modules-and-types.md#1-interfaces) |

A program stays in C when it is part of the boot path, or when it must work without the TObjC runtime. Each such program is listed in [os/README.md](../../os/README.md) with its reason.

### Order: after ARC and the Foundation

Programs move to TObjC only after phases F4 (ARC) and F5 (the Foundation's collections and numbers) of M5. Until then, `zoo` and `shapes` stay the only TObjC programs.

### A system layer of classes

A new milestone, **M6**, builds a system layer as library modules of `os/user/lib/to/`. It wraps the C library and the system calls, and it does not replace them. The first classes:

| Class | Wraps |
|-------|-------|
| `TOFile` | `open`, `read`, `write`, `close`; standard input, output and error |
| `TODirectory` | `opendir`, `readdir`, `mkdir`, `rmdir` |
| `TOPath` | path names: components, joining |
| `TOProcess` | arguments, signals, the system's names; `fork`, `exec` and `wait` when `sh` needs them |
| `TOError` | `errno` and its message: a failed operation returns `nil` or `false`, and `TOError.last()` says why, until `throws` exists |

Their methods, and those of the classes added with them (`TOData`, `TOFileStatus`), are decided in [ADR-0036](0036-tobjc-system-layer.md).

### Migrating

- Utilities move one at a time, each in its own commit.
- A moved utility MUST behave as before. Its output, exit status and error messages in the boot tests stay the same.
- The first ones are `wc` and `ls`, which use files and directories.
- **`sh` stays in Tri-C** until TObjC has `throws` and the system layer has `fork`, `exec` and `wait`. Its move is then decided by an ADR of its own.

### Size, measured

M6 measures the executables of the system disk ([ADR-0036](0036-tobjc-system-layer.md#sizes-measured-after-m6d)). If the system layer makes each program much larger, shared libraries become a decision of their own. They would need dynamic linking in `tld` and the kernel, and are outside this ADR.

### Tests

- `tobjc`'s tests check the compiler and the system layer's module on the C they generate, without booting.
- A moved utility is checked by boot tests, each a session that runs several utilities in turn, instead of one boot per program. Their expected output is produced by the C versions before they are removed.

## Alternatives considered

### Everything in TObjC, the kernel included

A kernel in TObjC would need `libtobjc` in the kernel, with allocation and message sending in trap handlers. That reverses [ADR-0028](0028-triune-os-kernel.md) and gains nothing for teaching that the userland does not show.

### Migrate now

Moving the utilities before ARC and the Foundation would produce programs that manage memory by hand and call C for every collection. They would have to be rewritten after F4 and F5.

### Keep TObjC for demos only

The system would show TObjC in two toy programs, and the language would never meet the needs of real programs: files, errors, arguments. Using it for the userland is what tests the language.

## Consequences

- The roadmap gains milestone M6, "Userland in TObjC", after M5.
- Phases F4 and F5 become prerequisites of M6. F5's Foundation is designed with the utilities in mind: strings that split and join, arrays, dictionaries.
- Each TObjC program is larger than its C version, until shared libraries are decided. After M6, a utility is about 65 000 octets larger: the runtime, the Foundation and the system layer ([ADR-0036](0036-tobjc-system-layer.md#sizes-measured-after-m6d)).
- Changes to `tobjc/language.md` cost more as more programs use it. The language should reach *Stable* before `sh` moves.
- The errors of the system layer are reported by `TOError.last()` until `throws` exists. They change when `throws` arrives: [ADR-0037](0037-tobjc-errors-and-defer.md#7-the-system-layer) makes the layer throw.
