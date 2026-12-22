# ADR-0084: Write every change of the disk through a journal, many calls at a time

- **Status:** Proposed
- **Date:** 2026-12-21
- **Affects:** `os/kernel/` (`log.c`, `bio.c`, `fs.c`), `os/src/mkfs.rs`, [os/interface.md](../../os/interface.md)

## Context

The file system of [ADR-0029](0029-triune-os-file-system.md) writes each changed block to the disk at once. One call changes several blocks: `rename` changes one or two directories and up to four inodes. A machine that stops between two of those writes leaves a file with no name, a name with no file, or a block that two files own. That ADR left a journal for later, and [ADR-0078](0078-writes-that-lose-nothing.md) put right the calls that fail, not the machine that stops.

The roadmap asks that each call happens whole or not at all, and leaves open how: a journal, as in xv6 and ext3, or copy-on-write, as in ZFS. It recommends the journal.

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

### On the disk

The file system gets a **log** after the superblock: one header and 54 blocks. The superblock gains a seventh word, `logstart`, and its magic becomes the trytes 84, 70, 52 (`TF4`, 20 147 243 322).

The header holds words: `count`, the number of blocks in the log; `check`, a sum of the words after it; `sequence`, which grows by 1 with each commit; and `count` block numbers, where the blocks belong. `check` starts at `count` and, for each word *w* that follows, becomes (`check` × 1 000 001 + *w*) mod 3²⁷, balanced.

### Transactions

1. A call that changes blocks changes them in the cache only. The kernel keeps those blocks in the cache and lists them in the open **transaction**. A block changed twice is listed once.
2. **Commit** writes the blocks of the transaction to the log, then the header. That write is the moment at which the transaction happens.
3. The kernel then writes each block to its place, and a header with `count` 0.

At boot, a header with `count` over 0 and a right `check` names a transaction that happened: its blocks are copied to their places again. Any other header names none. Copying twice does no harm, so the machine may stop during this too.

File data goes through the log as well as metadata.

### Many calls in one transaction

A transaction takes the changes of many calls. It is committed:

- when a call begins and fewer than 27 blocks of the log are free, the most that one call changes;
- by `fsync`, `fdatasync`, `sync` and `msync` with `MS_SYNC`;
- when no process can run, so when the system waits for a key;
- at a clock tick, or at a call that changes files, once the oldest change is 5 seconds old;
- before the machine stops because `init` ended.

So after a stop the disk holds what it held after some call: every call before that one, whole, and none after it.

A `write` of more than 12 blocks is several steps, each whole. So are the frees of a process that ends, one for each file. POSIX does not promise more. So a copy of a file that a stop cuts short leaves a file cut after one of its writes, as on other systems.

### Failures

- If the disk refuses a block of the log, the transaction stays open. `fsync` and `sync` fail with `EIO`, and the kernel tries again at the next commit. When the log is full and cannot be committed, calls that change files fail with `EIO`.
- If the disk refuses a block at its place, after the commit, the log keeps it. The kernel copies the log again before anything else may change; until it can, those calls fail with `EIO`.
- A panic commits nothing: what the kernel holds may be wrong.

### Limits

- The cache grows from 32 to 81 blocks, since changed blocks wait in it.
- A call may change each block of the map. So the map has at most 9 blocks, and a disk at most 19 683 blocks: 43 046 721 octets.

## Alternatives considered

### Copy-on-write, as in ZFS

A change writes new blocks up to a new root, and the root's write is the commit. It gives snapshots, and needs a new layout for the whole file system, with reference counts. A log is one module beside the file system that exists.

### Commit at each call, as xv6 does when one process runs

Nothing is ever lost, but each call costs at least two writes of the header more. With many calls in one transaction a block that changes a hundred times is written twice.

### Metadata only, as ext3 does by default

File data would be written once instead of twice. Then a file could be long and hold what the block held before, unless data is written first, and an overwrite is not ordered with other calls. Everything in the log is the simplest rule to state, and to test.

### No `check`, as in xv6

xv6 takes for granted that the disk writes a block whole or not at all. The host does not promise this of a file, so half a header must be told from a whole one.

## Consequences

- A file whose last name goes while a program has it open keeps its blocks if the machine stops then. At boot the kernel looks at every inode and frees those without a name.
- A stop never needs a repair. `tos fsck` checks a disk image, to find errors of the kernel and of the host.
- What was written in the last seconds can be lost, unless the program calls `fsync`. When the system waits for the user, nothing is.
- An error of the disk shows at `fsync`, not at `write`, as on Linux.
- Every block is written twice.
- Disks of the format `TF3` cannot be used; `tos run` keeps them under another name.
