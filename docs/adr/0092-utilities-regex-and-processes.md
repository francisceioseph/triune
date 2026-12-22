# ADR-0092: Utilities, regular expressions, and how ps learns of processes

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** `/bin`, the C library, `System`, [os/interface.md](../../os/interface.md) (`/dev/processes`, `getrusage`, `clock_gettime`), `/usr/share/man`

## Context

After [ADR-0091](0091-the-shell-that-scripts-expect.md) scripts find the shell that they expect, but not the programs: there is no `find`, `sed`, `cut`, `tr`, `xargs`, `diff`, `tar`, `make`, `ps` or `man`, and `grep` finds fixed strings only. The utilities there have few of the options of POSIX. The C library has no `<regex.h>`, which `grep`, `sed`, `find` and most software that would come from elsewhere need.

`ps` needs something new from the kernel: nothing tells a program which processes there are.

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

### Processes

- **`/dev/processes`**, major number 8, gives a line of text for each process: numbers with blanks between them, and the name last ([os/interface.md §3](../../os/interface.md#the-processes)). A read gives whole lines, as many as fit, so a line is always of one moment. Anyone may read it, as in most Unix systems; it tells no arguments, since the kernel does not keep them.
- **The time a process runs** is counted: at each switch, from the last switch or the last wait for an interrupt. `getrusage` gives it in `ru_utime`, and `clock_gettime` has clock 2, `CLOCK_PROCESS_CPUTIME_ID`. The kernel does not divide it between the program and itself, because that would read the clock, a call of the firmware, twice in every system call.

### Regular expressions

`regcomp` and `regexec` are written for this library, after Thompson and Pike: the pattern becomes a program, and all ways through it are followed at once, so the time grows with the pattern times the text. Tags in the program choose the leftmost and longest match, and the parts, as POSIX asks. One rule is not followed: the turns of a repetition are not compared with each other, so `(a|ab|b)*` may give another last turn than elsewhere. Back-references, `\1` to `\9`, cannot be found this way; only a pattern that has them is tried one way after another.

### Utilities

- They are TObjC programs over `System`, as in [ADR-0036](0036-tobjc-system-layer.md), which gains `TOOptions` and `TOPattern`. They have the options of POSIX that mean something here, and few others.
- **Tests compare them with GNU.** The scripts of [os/tests/utilities/](../../os/tests/utilities/) must write here what they write on the host. Where GNU and POSIX differ, the program follows POSIX and the script stays away from it: `N` in `sed` on the last line ends without writing it.
- **`make`** is that of POSIX, with pattern rules (`%.o: %.c`), `!=` and the four other assignments, because most makefiles use them. It has no rules of its own, since there is no compiler here yet, no functions such as `$(wildcard …)`, and takes `-j` without doing two things at once.
- **`tar`** writes `ustar`, with a header of `pax` for a name that is too long, and also reads the long names of GNU. An archive cannot write outside the directory: a leading `/` goes, a name with `..` is refused, and symbolic links that lead out are made after everything else.
- **`diff`** finds the least changes, with the algorithm of Myers in linear space, and writes commands or, with `-u`, hunks.

### Manual pages

The page of a program is the comment at the head of its source. `tos` writes it to `/usr/share/man`, and leaves the references to ADRs out. So every program has a page, and there is one text to keep right. A port brings its page in its `root/`.

## Alternatives considered

### A file system `/proc`

It is what Linux has, and shows each process as a directory. It needs a second kind of file system beneath every call for files. One device answers the only question there is now. If debuggers or services need more, `/proc` can come, and `ps` would be the only program to change.

### A system call for the table

`sysctl` of BSD is one. A structure in binary must be the same for ever, or change its size, and a shell script cannot read it.

### Port the utilities

Those of BSD or `sbase` would follow POSIX from the start. They would be C from elsewhere, and not an example of this system's language.

### Backtracking for every regular expression

It is shorter, and `sed` and `grep` could hang on `(a*)*b`.

### Pages in `mdoc`

They need `mandoc` or `troff`, and a second text for each program.

## Consequences

- Fourteen new programs: `basename`, `cmp`, `cut`, `diff`, `dirname`, `find`, `make`, `man`, `ps`, `sed`, `tar`, `tr`, `tty` and `xargs`. `/bin` and `/lib` take 2 112 232 octets.
- The C library grows from 68 380 to 112 774 octets, once for all programs; it gains `<regex.h>`, `<glob.h>`, `<libgen.h>`, `<strings.h>`, `<sys/times.h>`, and what was missing from `<string.h>` and `<stdlib.h>`.
- Each switch of processes reads the clock once, which costs 0.2% of the instructions of a session.
- The comment at the head of a program is now read by people who use it, and must say what its options do.
