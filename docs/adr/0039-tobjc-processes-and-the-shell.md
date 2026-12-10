# ADR-0039: Give the system layer processes, pipes and redirection, and write `sh` in TObjC

- **Status:** Proposed
- **Date:** 2026-12-10
- **Affects:** `os/user/lib/to/System.to`, `os/user/bin/sh`, [ADR-0033](0033-tobjc-userland.md)

## Context

[ADR-0033](0033-tobjc-userland.md#migrating) kept `sh` in Tri-C until TObjC had `throws` and the system layer had `fork`, `exec` and `wait`. [ADR-0037](0037-tobjc-errors-and-defer.md) brought `throws` in M7. The layer still cannot start a program, wait for it, connect two programs with a pipe or redirect a file.

`sh` is the program the boot tests use most: every session goes through it, with pipelines, redirections, background jobs, built-ins and error messages. Moving it with the same output tests the language and the layer on a real program.

## Decision

### 1. Processes in `System`

| Method | Does |
|--------|------|
| `TOProcess.fork() throws -> int` | `fork`: the child's id in the parent, 0 in the child. Standard output is flushed first. |
| `TOProcess.execute(_ arguments: TOArray<TOString>) throws` | `execvp` of `arguments.at(0)` with the arguments; returns only by throwing, about the program's name |
| `TOProcess.exit(_ status: int)` | `exit`, which flushes standard output |
| `TOProcess.wait(for pid: int) throws -> TOProcessStatus` | `waitpid(pid, …, 0)` |
| `TOProcess.waitAny() -> TOProcessStatus?` | `wait`; `nil` when no child is left |
| `TOProcess.finished() -> TOProcessStatus?` | `waitpid(-1, …, WNOHANG)`; `nil` when no child has ended |
| `TOProcessStatus` | `readonly int identifier`, `exitStatus` and `signal`: 0 unless the process was killed by a signal |
| `TOPipe.open() throws -> TOPipe` | `pipe`: `readonly TOFile reading` and `writing` |
| `TOFile.move(to d: int) throws` | `dup2` of the file to descriptor `d`, then closes the file's own descriptor |
| `TOPath.setCurrent(_ path: TOString) throws` | `chdir` |

- **`fork` flushes standard output.** A child inherits the parent's buffer, and would write it again when it flushes its own. The C `sh` avoided this because its buffer was empty at each `fork`, except after a background job on the same line.
- **`waitAny` and `finished` return optionals.** "No child" is how their loops end, not an error.

### 2. `sh` in TObjC

- `sh` is rewritten in TObjC over these classes. It keeps the grammar, the built-ins `cd`, `exit` and `wait`, the process ids it creates, and every message of the C version.
- Its messages use `report(program:)`: `"sh: cd"` for `cd`, `"sh"` for a redirection, `"sh: pipe"` and `"sh: fork"`. An `execute` that throws `ENOENT` gives `sh: NAME: command not found`.
- `init`, `fault`, `spin`, `true` and `false` stay in Tri-C, as [`os/README.md`](../../os/README.md) explains.

## Alternatives considered

### One `spawn` call, as `posix_spawn`

`TOProcess.spawn(arguments:input:output:)` would fork, redirect and execute in one method, and the child would never run TObjC code of the program. But `sh` reports a failed redirection from the child, with its own message, and a pipeline closes the other end of each pipe in each child. The calls of C, one method each, let `sh` keep its behavior.

### Keep `sh` in Tri-C

`sh` is the last utility with logic of its own in C. Keeping it would leave the layer without processes, which programs written later would need too.

## Consequences

- With a background job and another command on the same line, `a & b`, the `[pid]` line of `a` now comes before the output of `b`, since `fork` flushes it. No test writes such a line.
- `sh` grows from 33 876 octets in Tri-C to 136 596 in TObjC, measured with `tos::program` on 2026-12-10. Each `fork` copies the larger image, and the session `ls /bin | wc -l` runs 10.8 million instructions instead of 7.8 million.
- The boot test that pipes `/bin/sh` through `wc` moves four times as many octets. The kernel's pipes copied one tryte at a time, with a walk of the page table for each: that session ran 188 million instructions. They now copy a run of trytes at a time, up to the end of the ring, and it runs 52 million; the boot tests take 33 s instead of 76 s.
- `sh` drops no word of a command, where the C version kept the first 63.
- A prompt for a working directory longer than 127 octets shows the directory, where the C `sh` showed `?`.
