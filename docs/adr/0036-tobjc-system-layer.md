# ADR-0036: Give TObjC programs a system layer of classes, report errors through `TOError.last()`, and move the utilities one group at a time

- **Status:** Accepted; section 2 superseded by [ADR-0037](0037-tobjc-errors-and-defer.md#7-the-system-layer)
- **Date:** 2026-12-10
- **Affects:** `os/user/lib/to/`, `os/user/bin/`, `tobjc/runtime/Foundation.to`, `tos`, the roadmap

## Context

[ADR-0033](0033-tobjc-userland.md) moves Triune OS's utilities to TObjC in milestone M6, over a system layer of classes, and leaves that layer's methods to an ADR of their own. Phases F4 and F5 of M5 are done: TObjC has ARC ([ADR-0034](0034-tobjc-arc.md)), and a Foundation with numbers, arrays, dictionaries and generic collections ([ADR-0035](0035-tobjc-ternary-control-and-foundation.md)).

Several questions are left open:

- how a failed operation reports its error, while TObjC has no `throws`;
- what holds the octets of a file, which may be zero, while a `TOString` ends at its first zero octet when made from C;
- how a utility formats its output, such as `wc`'s columns of `%7ld`;
- which programs move, and which stay in C.

Sizes, in octets, measured with `tos::program` on 2026-12-10 before M6:

| Program | Language | Executable |
|---------|----------|------------|
| `true` | Tri-C | 25 752 |
| `wc` | Tri-C | 29 170 |
| `ls` | Tri-C | 28 588 |
| `zoo` | TObjC | 75 012 |

## Decision

### 1. One module, `System`

The layer is one library module, [os/user/lib/to/System.to](../../os/user/lib/to/System.to), `module System;`. Programs write `import System;`. It wraps the C library and the system calls, and it is the only module of `os/` that uses `cimport`, besides the Foundation.

| Class | What it gives |
|-------|---------------|
| `TOError` | `class func last() -> TOError?`; `readonly int code`, an errno value; `description()`, the message `strerror` gives |
| `TOData` | octets, any of them zero: `count()`, `octet(at:) -> int`, `octets() -> const unsigned char *`, `append(_:)`, `init(string:)`, `string()` |
| `TOFile` | `class func reading(_:)`, `writing(_:)`, `appending(_:) -> TOFile?`; `standardInput()`, `standardOutput()`, `standardError()`; `read(max:) -> TOData?`; `readLine() -> TOString?`; `write(_ s: TOString) -> bool`; `write(data:) -> bool`; `close()`; `class func remove(_:) -> bool`, which removes a file that is not a directory |
| `TOFileStatus` | `class func of(_ path: TOString) -> TOFileStatus?`, the `stat` of a path; `readonly bool isDirectory`, `isDevice`; `readonly long links`, `size` |
| `TODirectory` | `class func names(at:) -> TOArray<TOString>?`, every name in a directory, `.` and `..` included, in the directory's order; `class func make(_:) -> bool`, with mode 0755; `class func remove(_:) -> bool`, of an empty directory |
| `TOPath` | `class func joining(_:_:) -> TOString`, two names with `/` between them; `class func current() -> TOString?`, the working directory |
| `TOProcess` | `class func arguments(argc:argv:) -> TOArray<TOString>`; `class func identifier() -> int`, the process's id; `class func kill(_ pid: int, signal: int) -> bool`; `class func terminate() -> int`, the signal `kill` sends by default; `class func systemNames() -> TOArray<TOString>?`, the system, node, release, version and machine that `uname` gives |

- The methods of `TOFileStatus`, `TODirectory`, `TOPath` and `TOProcess`, past `arguments(argc:argv:)`, were written with the programs that first use them, in the steps below.
- `fork`, `exec` and `wait` are *Later*: no utility of M6 needs them, and `sh` stays in C.

### 2. Errors: `T?`, and `TOError.last()`

- An operation that fails returns `nil`, or `false` when it has no result.
- It records the error first. `TOError.last()` returns it, or `nil` if no operation of the layer has failed.
- The last error stays until another operation fails. It is not cleared by one that succeeds, as `errno` is not.
- The layer keeps the errno value as an integer, not as an object, so no object outlives `main`.

This changes when `throws` arrives ([ADR-0033](0033-tobjc-userland.md#consequences)).

### 3. Octets: `TOData`

- `TOData` holds octets with their count, any of them zero. It is what `TOFile` reads and writes. A `TOString` is text: `string()` turns data into one, up to its first zero octet.
- **`octets()` gives the octets themselves,** read-only, for loops that look at each one. They are valid until the data changes or is freed.
  - It exists for speed: one message for each octet made `wc` of `/bin/sh`, about 34 000 octets, take 35 s longer in the debug tests.
  - With `octets()`, it takes 2 s longer than the C `wc`.
  - It follows the precedent of `id *` in the Foundation ([ADR-0035](0035-tobjc-ternary-control-and-foundation.md#2-the-foundation-written-in-tobjc)): a C pointer where a loop needs one.
- `octet(at:)` stays for code that reads a few octets.

### 4. Files and output

- **Other files.** A `TOFile` holds a file descriptor. Files opened by path are closed by `close()` or when the object is freed; the standard files never are.
- **Standard output and standard error** write through the C library's `stdout` and `stderr`.
  - Their order with `TOString`'s `print()` is kept, and the output is flushed when the program exits.
  - Writing to standard error flushes standard output first, so that a message comes after the output before it.
  - Other files are written with `write` directly.
- **`readLine()`** reads through a buffer of the `TOFile`, which `read(max:)` reads first. A line is returned whole, with its new line, however long it is.
- **Standard input.** Reading it flushes standard output first, as the C library's `stdin` does.
- **`grep` reads whole lines.** The C `grep` read lines of at most 511 octets with `fgets`, and split longer ones; the TObjC one tests each line whole. No test depends on lines that long.

### 5. Formatting, in the Foundation

The utilities format without `printf`, with methods that this ADR adds to the Foundation's extension of `TOString`:

| Method | Gives |
|--------|-------|
| `padded(toWidth:) -> TOString` | the string with spaces before it, as `%7s` |
| `compare(_:) -> trit` | −1, 0 or 1 by the octets, as `strcmp`'s sign |
| `hasPrefix(_:) -> bool`, `contains(_:) -> bool` | whether the string begins with, or holds, another |
| `octet(at:) -> int` | one octet, from 0 to 255 |
| `substring(from:)`, `substring(from:to:)` | part of the string |
| `longValue() -> long` | the decimal integer the string begins with, as `atol` |

A number is written with `#(n).description()`, `TONumber`'s, so `TOString` needs no initializer from a `long`.

`TOArray` gains `sorted() -> TOArray<Element>`, a sorted copy, for `ls`. It sorts by inserting each element in turn, comparing by `compare:`, which every element MUST answer with a `trit`. Equal elements keep their order.

### 6. What moves, and what stays in C

| Program | Language | Why |
|---------|----------|-----|
| `wc`, `ls`, `cat`, `cp`, `echo`, `grep`, `kill`, `mkdir`, `pwd`, `rm`, `uname`, `hello` | **TObjC** | the utilities of [ADR-0033](0033-tobjc-userland.md) |
| `init`, `sh` | Tri-C | the boot path ([ADR-0033](0033-tobjc-userland.md#what-is-written-in-tobjc-and-what-stays-in-c)) |
| `fault`, `spin` | Tri-C | they test the kernel with C on purpose: a store through a null pointer, a loop that never yields |
| `true`, `false` | Tri-C | the smallest programs, against which the others are measured |

- A program that moves MUST keep its output, exit status and error messages. Its C file is removed in the same commit.
- **No utility uses `cimport`.** Only `System` and the Foundation reach C.
- Four boot tests, `the_utilities_in_tobjc_behave_as_in_c`, `the_file_utilities_in_tobjc_behave_as_in_c`, `grep_and_rm_in_tobjc_behave_as_in_c` and `the_process_utilities_in_tobjc_behave_as_in_c`, each hold one session that runs moved utilities, with their errors. Their expected output was produced by the C versions.

### 7. `tos` builds the libraries once

`tos` compiles the C library, `libtobjc` with the Foundation, and the library modules of `os/user/lib/to/` once in a process, and reuses their objects for every program. Without that, each TObjC program on the system disk would compile them again.

### Steps

| Step | Content |
|------|---------|
| M6a | this ADR; `TOError`, `TOData`, `TOFile`, `TOProcess.arguments`; the `TOString` methods; `wc` |
| M6b | `TOFileStatus`, `TODirectory`, `TOPath`, a sorted copy of an array; `ls` |
| M6c | `cat`, `cp`, `echo`, `grep`, `mkdir`, `rm`, `pwd` |
| M6d | `kill`, `uname`, `hello`; the sizes of the system disk's programs |

Each step is its own commit.

### Sizes, measured after M6d

Executables in octets, measured with `tos::program` on 2026-12-10: before M6, at commit `c4f39f6`, and after M6d.

| Program | Before M6 | After M6d |
|---------|-----------|-----------|
| `cat` | 27 050 | 92 524 |
| `cp` | 27 152 | 92 620 |
| `echo` | 26 190 | 90 732 |
| `grep` | 28 040 | 95 414 |
| `hello` | 26 082 | 91 628 |
| `kill` | 26 602 | 92 364 |
| `ls` | 28 588 | 100 672 |
| `mkdir` | 26 394 | 91 372 |
| `pwd` | 25 904 | 90 460 |
| `rm` | 26 736 | 92 300 |
| `uname` | 26 194 | 91 484 |
| `wc` | 29 170 | 103 142 |
| `zoo` | 75 012 | 82 182 |
| `shapes` | 66 760 | 73 984 |
| `init`, `sh`, `fault`, `spin`, `true`, `false` | 163 640 together | unchanged |
| **All programs** | **629 514** | **1 444 518** |

- The programs take 30% of the system disk, of 2187 × 2187 = 4 782 969 octets, against 13% before M6. Space does not call for shared libraries yet.
- A TObjC program that imports nothing, with an empty `main`, is 64 924 octets: the runtime and the Foundation. `System` and the utility's own code add about 26 000 to 39 000. Splitting `System` into one module per class would save less than a third of a utility, so it stays one module.

## Alternatives considered

### An error out-parameter, `open(path, error: &e)`

This is how Objective-C reports errors. TObjC has no address of an object variable that ARC counts, so this would need a language change before `throws`, which would replace it anyway.

### A generic `TOResult<Value>` in the Foundation

This is closer to Swift, but it is a new generic class in the module every program links. Every call site would also unwrap two cases where `guard let` unwraps one.

### File octets in a `TOString`

`TOString` already stores its length, so it could hold zero octets. But strings are made and compared as text across the Foundation, through `cString`, and data that is not text would leak into it. `TOData` keeps the two apart, as Foundation's `NSData` and `NSString` do.

### `printf` in the utilities

This is less code, but every utility would `cimport "stdio.h"`, and its output would be C's, not the layer's. The utilities should show the language, not C in another syntax ([ADR-0033](0033-tobjc-userland.md#keep-tobjc-for-demos-only)).

### One module for each class

Programs would link only the classes they import. But the classes depend on each other (`TOFile` on `TOData` and `TOError`), and the sizes measured in M6d decide whether splitting is worth it.

## Consequences

- Every moved utility is about 3.5 times larger: `wc` is 103 142 octets in TObjC, against 29 170 in C. The Foundation and `System` are linked whole into each program. Shared libraries remain a decision of their own ([ADR-0033](0033-tobjc-userland.md#size-measured)): the cost they would cut today is the time to load programs, not the space.
- The Foundation grows, and so does every TObjC program, `zoo` included.
- A program reads a file's octets through `octets()`, a C pointer: the one place where the utilities touch C values.
- **Running a TObjC program takes longer, because the kernel loads more octets.** In the debug tests, before the change below, a TObjC utility of about 90 000 octets took about 2 s to run from the shell, against 0.8 s for `true` in C; a C program padded to 154 000 octets took 2.8 s, so the size, not the runtime's start, is the cost. The boot tests took 34 s before M6c and 52 s after it.
- **So `exec` loads faster.** It decoded each tryte with a call, a division and a walk of the page table; it now decodes a run of trytes inside one page at a time, and `memmove_t` and `kalloc` move and clear a word at a time. The session `ls /bin | wc -l` runs 7 789 373 instructions instead of 16 992 398, and the boot tests take 25 s.
- The C library stays, under the system layer, and `init` and `sh` still use it directly.
