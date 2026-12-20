# ADR-0041: Pass an environment through `execve`, above `argv` on the stack, as Linux does

- **Status:** Accepted; the limits of `execve` superseded by [ADR-0074](0074-null-device-and-longer-arguments.md)
- **Date:** 2026-12-10
- **Affects:** [os/interface.md](../../os/interface.md) §1, §2 and §6, the C library, `System`, `init`

## Context

Milestone M10 moves Triune OS toward POSIX ([ADR-0003](0003-posix-and-binary-interop.md)) in four areas: the environment and the shell, files, time and signals. The shell's variables, `export` and the search of `PATH` all rest on an environment, which Triune OS does not have:

- a program starts with `a2` = 0 ([interface §1](../../os/interface.md#start));
- `execve` ignores its `envp`;
- `getenv` always returns `NULL`;
- `execvp` looks only in `/bin`.

## Decision

### 1. The kernel

- `execve(path, argv, envp)` copies the strings of `envp` as it copies those of `argv`. A null `envp` is an empty environment.
- The new program finds them as on Linux:
  - the environment's strings and then the arguments' strings are written below the top of the stack;
  - below them is the array `argv`, `argc` + 1 pointers of 8 octets, the last 0;
  - the array `envp` follows `argv` at once, one pointer per string, the last 0;
  - `a2` holds the address of `envp`, which is `a1` + 8 × (`argc` + 1).
- The limits are:

  | Limit | Value |
  |-------|------:|
  | arguments | 16 |
  | strings of the environment | 32 |
  | octets in one string, its 0 excluded | 255 |
  | octets in all the strings, their 0s included (`ARG_MAX`) | 4096 |

  Going past any of them gives `E2BIG`. `ARG_MAX` keeps the strings to less than a third of the stack's 8 pages (17 496 octets).

### 2. The C library

- `_start` passes `argc`, `argv` and `envp` to `__start`, which sets `environ` and calls `main` with all three.
- `getenv`, `setenv`, `unsetenv` and `putenv` work on `environ`. The first change copies the array to the heap; the strings themselves are not copied, except by `setenv`, which makes `name=value`.
- `execv` and `execvp` pass `environ`.
- `execvp` searches the directories of `PATH` in order: an empty entry is the working directory, and `/bin` is the default when `PATH` is not set. It stops at the first program it can run. It fails with the last error other than `ENOENT`, or `ENOENT`.

### 3. The system and its programs

- `init` starts the shell with `PATH=/bin` and `HOME=/`.
- `System` gains the class methods `TOProcess.variables()`, the variables `NAME=value` in order; `variable(named:)`, a value or `nil`; `setVariable(_:to:)`; and `unsetVariable(_:)`. The two setters throw `TOSystemError` with `EINVAL` for an empty name or one that holds `=`.
- `env` writes the environment, one variable per line. It can also run a command after the assignments `NAME=value` that change the environment, starting from an empty one with `-i`. A failed assignment exits with 125, and a command it cannot run with 127.

## Alternatives considered

### The environment in a file, or in the kernel

Plan 9 keeps the environment in a file system, `/env`. That would make variables shared between processes and would need a new kind of file. Every POSIX program expects `environ` in its own memory instead.

### No limit of its own

Linux limits the strings to a quarter of the stack. Triune OS has only 8 pages of stack, so a fixed `ARG_MAX` of 4096 octets is simpler to state and to test.

## Consequences

- The shell of M10c can export variables, and every program finds `PATH` and `HOME`.
- `execvp` now depends on `PATH`. A program run with an empty environment still finds `/bin`.
- The kernel copies the strings into one buffer of 4096 octets instead of 16 buffers of 256.
- A process's first stack frame is up to `ARG_MAX` + 400 octets lower than before.
