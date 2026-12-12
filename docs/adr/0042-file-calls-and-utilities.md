# ADR-0042: Add `renameat`, `linkat`, `faccessat` and `ftruncate`, and the utilities that use them

- **Status:** Accepted
- **Date:** 2026-12-10
- **Affects:** [os/interface.md](../../os/interface.md) §2, the kernel, the C library, `System`, the utilities of `/bin`, `tos`

## Context

Milestone M10 moves Triune OS toward POSIX ([ADR-0003](0003-posix-and-binary-interop.md)). The kernel cannot rename a file, give it a second name, tell whether it exists without opening it, or change its length except to empty it. So `mv`, `ln`, `test -e` and the shell's scripts of M10c have nothing to stand on.

The file system of [ADR-0029](0029-triune-os-file-system.md) already counts the links of each inode and frees it when the count reaches 0, and its directory entries have a fixed size. So the calls need no change to the disk format.

## Decision

### 1. Four system calls

They have Linux's numbers and meaning, with these restrictions:

| `a5` | Call | Arguments | Restrictions |
|-----:|------|-----------|--------------|
| 37 | `linkat` | olddirfd, old, newdirfd, new, flags | `EPERM` for a directory; flags are ignored |
| 38 | `renameat` | olddirfd, old, newdirfd, new | see §2 |
| 46 | `ftruncate` | fd, length | a file open for writing, else `EINVAL`; zeros fill a file that grows |
| 48 | `faccessat` | dirfd, path, mode | files have no permissions: 0 if the path exists, else `ENOENT`; `EINVAL` for a mode outside 0 … 7 |

The dirfds follow §3 of the interface: `AT_FDCWD`, or any value with an absolute path.

### 2. `renameat`

- It moves a file, a device or a directory from one directory to another, or within one.
- If `new` exists, it is replaced:
  - a file only by a file, else `EISDIR`;
  - a directory only by a directory, and only an empty one, else `ENOTDIR` or `ENOTEMPTY`.
- Renaming a name onto another name of the same inode does nothing.
- These give `EINVAL`:
  - a last element of `.` or `..` in either path;
  - a directory moved into itself or below itself.
- A directory moved to another parent gets its `..` entry rewritten. The old parent loses a link, and the new one gains one.

### 3. The C library and `System`

- **The C library:**
  - `rename` and `remove` in `<stdio.h>`;
  - `link`, `access` with `F_OK`, `X_OK`, `W_OK` and `R_OK`, `ftruncate` and `truncate` in `<unistd.h>`.
- **`System`:** `TOFile` gains the class methods:
  - `rename(_:to:)`;
  - `link(_:to:)`;
  - `exists(_:)`;
  - `truncate(_:size:)`.

### 4. Utilities

Each is written in TObjC, as since M6 ([ADR-0033](0033-tobjc-userland.md)). Each exits with 2 on a usage error.

| Utility | Does |
|---------|------|
| `mv FROM TO`, `mv FILE… DIR` | renames, or moves into a directory |
| `ln FROM TO`, `ln FILE… DIR` | hard links only: there are no symbolic links |
| `touch FILE…` | creates empty files; the times of files are M10d's |
| `head [-n N] [FILE…]` | the first N lines, 10 by default, with a heading `==> FILE <==` for each of several files |
| `tail [-n N] [FILE]` | the last N lines |
| `sort [-rn] [FILE…]` | by the octets, or by the number a line begins with; ties by the octets |
| `uniq [-c] [FILE]` | drops lines equal to the one before; `-c` writes each count in 7 columns |
| `tee [-a] [FILE…]` | copies standard input to standard output and to the files |
| `test EXPR`, `[ EXPR ]` | exits with 0 for true, 1 for false, 2 for an error. Unary `-e -f -d -s -z -n`; binary `= != -eq -ne -lt -le -gt -ge`; `!`, `-a`, `-o` and parentheses. A word alone is true when not empty |

- `/bin/[` is a second link to `/bin/test`, made by `tos` when it builds the system disk.
- `test` tells which name it was called by from the last element of `argv[0]`.

## Alternatives considered

### `renameat2` with flags

Linux's newer call has flags for exchanging two names and for refusing to replace. Nothing in Triune OS needs them yet, and `renameat` keeps the C library's `rename` a direct call.

### `test` built into the shell

Shells build `test` in for speed. Triune OS has no shell functions or scripts yet, so a separate program is simpler and is also usable from C with `exec`. The shell of M10c may build it in later without changing its meaning.

## Consequences

- The shell of M10c can use `test`, `[` and `mv` in its scripts, and the boot tests can check moving, linking, sorting and testing through the shell.
- A crash in the middle of `renameat` can leave both names, or neither, on the disk. The file system has no log ([ADR-0029](0029-triune-os-file-system.md)), so this is accepted as for every other call.
- `tail` keeps every line of its input in memory, which is enough for the files Triune OS holds, at most 1 620 567 octets.
- `ls /bin` lists ten more programs.
