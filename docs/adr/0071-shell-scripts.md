# ADR-0071: Run scripts with the shell, with functions, `case`, `$(…)` and arithmetic

- **Status:** Proposed
- **Date:** 2026-12-19
- **Affects:** `/bin/sh`, [os/sh.md](../../os/sh.md), `execvp` in the C library, `TOFile` in `System`

## Context

Milestone M21 runs software that was not written for Triune OS. Most such software comes with shell scripts, and the shell of [ADR-0043](0043-shell-language.md) cannot run one: it only reads standard input, and it left functions, `case`, `$(…)`, arithmetic, here-documents, positional parameters and other descriptors for later, to "come one at a time without changing what is decided here". This is that time.

The kernel stays as it is. A process has 8 pages of stack ([interface §1](../../os/interface.md#1-programs)), a pipe holds 2100 octets, and `execve` takes 16 arguments.

## Decision

### 1. Where commands come from

- `sh FILE [ARG…]` runs the commands of a file, and `sh -c COMMANDS [NAME [ARG…]]` those of an argument. Without either, `sh` reads standard input as before. It prompts, edits lines, gives jobs their own groups and takes the terminal only when standard input is a terminal.
- A file that is not an executable is a script, as POSIX says: when `execve` fails with `ENOEXEC`, `execvp` runs `/bin/sh` with the file and the arguments. So every program that uses `execvp` runs scripts, and the kernel does not know of them. A first line `#!/bin/sh` is a comment, and one that names another program has no effect.
- The shell reads a script whole, then reads and runs it one line of commands at a time. An error in how a command is written ends the script with status 2, after the lines before it have run.
- Messages of a script name it and the line: `build.sh: 12: nosuch: command not found`.

### 2. The language

The parts that [os/sh.md](../../os/sh.md) describes are added: positional parameters, `shift` and `set --`; functions and `return`; `case`; `until`, `break` and `continue`; `{ … }` and `( … )`; redirections of compound commands, functions and built-ins; `.` and `:`; `$(…)` and `` `…` ``; `$((…))`; redirections of any descriptor up to 9; here-documents; `read`; and `exec`.

`${NAME:-word}` and its relatives, `trap`, `set -e`, `eval`, `local`, `getopts` and aliases stay out until a script needs them.

### 3. How it runs

- The tree of commands stays. `break`, `continue` and `return` set why the shell is leaving, and lists and loops stop when it is set, as the tree has no other way to be left.
- A redirection of something that the shell runs itself keeps copies of the descriptors it replaces, and brings them back after. Children close those copies, so that a pipe does not stay open in a program that knows nothing of it.
- A list, a pipeline or a chain of `&&` that holds one command is that command in the tree. It costs less to run, and less stack.
- The shell looks at how much stack is left when it calls a function and when it reads a command inside another. Under 4200 octets, it says that there are too many calls inside each other and ends with status 2. A function that only calls itself gets about 100 calls deep.
- The commands of `$(…)` are read when the word that holds them is, so that quotes, comments and `case` inside them end where they should. They run in a child whose output the shell reads from a pipe.
- A here-document of up to 2000 octets goes through a pipe. A longer one, which a pipe cannot hold, goes into a file in `/tmp` that is removed as soon as it is open.
- `read`, and the shell itself when its commands come from something that is not a terminal, read one octet at a time, so that what follows a line is left for other programs.

### 4. Checked against another shell

The scripts of [os/tests/sh/](../../os/tests/sh/) run on Triune OS and must write what `dash` writes. What `dash` wrote is kept beside each script, so that the tests do not need it. Differences are listed in [os/sh.md](../../os/sh.md#differences-from-posix).

## Alternatives considered

### `#!` in the kernel

Linux reads the first line and runs the program it names. It is not part of POSIX. It would change the kernel and its interface for what `execvp` does already, and Triune OS has no other interpreter that scripts name. It can come later, without changing what works now.

### Port `dash`

It would give the whole language, and it is the kind of program that M21 is about. But it needs job control, `fcntl` and more signals than Triune OS has, and the shell would no longer be the largest example of TObjC.

### A stack that grows

More pages of stack would let functions go deeper. That changes the kernel's interface. About 100 calls are enough for scripts.

## Consequences

- Scripts with functions, loops and tests run as they are, if they keep to the list above.
- `sh` grows from 80 134 to 123 705 trytes of text. It reads tokens one at a time, as the parser needs them, so an empty line costs less than before: 26 336 instructions, against 32 039.
- With the step of the loop around it, a call of a function costs about 108 000 instructions, `i=$((i + 1))` 97 000 and `X=$(:)` 323 000. A script costs 3.6 million, most of it to load `sh`.
- `test` is still a program, so a loop that tests something forks each time.
- Triune OS has no `/dev/null`, which many scripts write to. It needs a device in the kernel, so it is not decided here.
- A glob that gives a program more than 15 names fails with "Argument list too long", as before. Built-ins and functions have no such limit.
