# ADR-0077: Answer with errors where the kernel stopped the machine or cut a name, and make the system disk larger

- **Status:** Proposed
- **Date:** 2026-12-21
- **Affects:** [os/interface.md](../../os/interface.md) §2 to §5, the kernel of Triune OS, the system disk, `tos run`

## Context

Programs that ran on the system on 2026-12-21 showed that the kernel fails its callers in four ways:

- **It stops the machine.** The kernel kept 48 inodes in memory. Four processes with 13 files open each need 52, within every limit of [interface.md §6](../../os/interface.md#6-limits), and the kernel stopped with `iget: no inodes`. A disk transfer that fails stopped it too.
- **It cuts names.** As [ADR-0029](0029-triune-os-file-system.md) decided, a name was cut at 24 octets. Two names that differ only after that were one file, so a program that wrote the second lost the first.
- **It gives the wrong reason.** A path that is too long gave `EFAULT`, and a file used as a directory `ENOENT`.
- **`getcwd` kept a string.** After a rename of a directory above it, the string named a path that no longer existed.

And the system disk was full as built: 29 of its 2187 blocks were free, 63 423 octets. A picture of Paint takes 540 686.

## Decision

### 1. The table of inodes cannot fill

An inode is in memory while an open file, a working directory or a running call holds it. Calls about files never sleep (ADR-0029), so one runs at a time, and `renameat`, which holds the most, holds six. The table gets one place for each of the 64 open files, one for each of the 32 processes, and 12 more: 108. The check stays in `iget`, and now finds only bugs of the kernel. A program that opens too many files gets `ENFILE` or `EMFILE`, as before.

### 2. A transfer that fails is `EIO`

The call that needs the block fails with `EIO`. `read` and `write` give the octets moved before it, if there are any. A block that cannot be marked free stays used: it is lost, but never given to two files. An inode that an entry names and that is free is `EIO` too, where it stopped the machine. If the superblock cannot be read at boot, the kernel still stops: there is nothing to run.

### 3. The errors of paths

| Case | Error |
|------|-------|
| a path of more than 127 octets, or a name of more than 24 | `ENAMETOOLONG` |
| an element before a `/` that is not a directory | `ENOTDIR` |
| an element that does not exist | `ENOENT` |
| a new name in a directory that was removed | `ENOENT` |

`execvp` goes on to the next directory of `PATH` after `ENOTDIR`, as after `ENOENT`.

### 4. `getcwd` looks

It goes from the working directory up by `..`, and finds in each directory the name of the one below. A directory that was removed gives `ENOENT`. The path may have more than 127 octets, which is the limit of what a call takes.

### 5. A system disk of 3⁸ blocks

It has 6561 blocks and 729 inodes. The programs take about a third. The format does not change, so an older disk goes on working; `tos run` says when the one it keeps is smaller, and that `--fresh` builds a new one without the user's files.

## Alternatives considered

### `ENFILE` when the inodes run out

A call would then fail within the limits that interface.md gives, for a reason no program can see. The larger table costs 60 × 19 words and removes the case.

### Keep cutting names, as xv6 does

Nothing that works would change. But data is lost without a sign. Longer names wait for a new format of directories, which milestone M24 plans.

### Keep the string of `getcwd`, and correct it at each rename

A rename would look at the working directory of every process. Looking when asked is simpler, and is right by construction. It reads more: a few blocks for each level, which are mostly in the cache.

### A disk of 3⁹ blocks

43 million octets leave more room, but the image takes 86 MB on the host, and each test that uses the system disk copies it. 3⁸ blocks take 29 MB.

## Consequences

- No limit of the interface can be reached that stops the machine.
- Programs that relied on names being cut now fail. None of Triune OS's did.
- A call that fails with `EIO` half way can leave a block or an inode that nothing names. The journal and `fsck` of M24 are for that.
- `getcwd` costs more in deep directories.
