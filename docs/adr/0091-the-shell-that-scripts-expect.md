# ADR-0091: The shell that scripts expect

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** `/bin/sh`, [os/sh.md](../../os/sh.md), `TOProcess` and `TOFile` in `System`, `fnmatch` and `sig2str` in the C library

## Context

[ADR-0071](0071-shell-scripts.md) left `${NAME:-word}` and its relatives, `IFS`, `trap`, `set -e`, `eval`, `local` and `getopts` out "until a script needs them". Scripts that come with other software use most of them, `configure` scripts all. [os/sh.md](../../os/sh.md#not-supported) also listed what the shell did in another way than POSIX says, and some of that was not on the list: `IFS= read -r line` changed `IFS` for good.

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

The shell learns what [os/sh.md](../../os/sh.md) describes. POSIX leaves little to decide, and where `dash` and POSIX agree the shell does as they do. The choices:

- **`trap`.** The handler of a signal only notes that it came. The shell runs the commands after the command that was running, and never in the middle of one. `wait` is the only command that a signal ends early, as POSIX asks. It blocks the signals, looks for a child that has ended, and sleeps with `sigsuspend`, so that no signal is lost between the two.
- **The end of the shell.** Every way out goes through one function, which runs the commands of `trap … EXIT`. A child forgets the traps of its parent, but keeps what the parent ignores.
- **`set -e`.** The commands that run programs, functions and built-ins, pipelines and `( … )` look at their own status. A count of the conditions around them (`if`, `while`, `&&`, `||` and `!`) says whether a failure is an answer or an end.
- **`local`** is not in POSIX, but `dash`, `bash` and most scripts have it. A variable keeps its value until the function changes it, as in `dash`, and gets the old one back at the end.
- **`getopts`** counts for the whole shell, as POSIX and `bash` have it. In `dash`, each function counts for itself.
- **`set -o pipefail`** comes from POSIX of 2024: the status of a pipeline is that of its last command that failed.
- **Patterns** are matched by `fnmatch` of the C library, for `case`, names of files and `${NAME#pattern}` alike. It adds classes such as `[[:alpha:]]`, and takes time in proportion to the pattern times the text, where the old one could take many times longer with each `*`.
- **An assignment before a built-in** that is not special ends with it.
- **`#!` options, aliases, `fc`, `times`, `ulimit` and `hash`** stay out.

The tests in [os/tests/sh/](../../os/tests/sh/) run on both systems, as in ADR-0071: seven more scripts must write what `dash` writes.

## Alternatives considered

### Run a trap in the handler

It would act at once, in the middle of anything the shell does, such as changing its variables. POSIX asks for the opposite.

### Port `dash`

ADR-0071 weighed it. With the calls of M25 it would now be possible. The shell in TObjC is an example that others learn from, and what was missing made it about 1 100 lines longer.

## Consequences

- Scripts that follow POSIX run, if they need no more than [os/sh.md](../../os/sh.md#not-supported) leaves out.
- `sh` grows from 233 496 to 309 894 octets. Booting to the prompt and out takes 15% more instructions, as more of it comes from the disk, and a call of a function 6% more.
- A program that exits on a signal while the shell has a trap for it is reported as before, since children do not keep traps.
