# ADR-0029: Give Triune OS a file system of words, in the style of MINIX and Unix v6, with blocks of one page

- **Status:** Accepted; the inode format superseded by [ADR-0044](0044-clock-and-time.md), names cut at 24 octets by [ADR-0077](0077-errors-instead-of-panics.md), writing through to the disk by [ADR-0084](0084-a-journal.md), the format of inodes and directories by [ADR-0085](0085-names-links-and-times.md), and polling the disk by [ADR-0087](0087-a-disk-that-takes-time.md)
- **Date:** 2026-12-09
- **Affects:** `os/kernel/` (`bio.c`, `fs.c`), `os/src/mkfs.rs`, the system disk

## Context

Triune OS needs files to hold its programs and the user's data ([ADR-0028](0028-triune-os-kernel.md)). The platform has a disk that moves blocks of 2187 trytes, one page, by DMA ([ADR-0026](0026-interrupt-controller-and-disk.md)). A file is a stream of octets for programs ([ADR-0003](0003-posix-and-binary-interop.md)), but the disk and the kernel's own records are made of trytes and words.

When planning M4, the project owner chose a file system of the project's own in the style of Unix v6, and later agreed to follow MINIX for its file system. Both are small: a superblock, inodes with direct and indirect block numbers, a map of free blocks, and directories that are files of fixed-size entries. The owner then asked for phases 3 to 6 without stopping, leaving this ADR *Proposed* for review.

## Decision

### Layout

A block is one page: 2187 trytes. The disk holds:

| Blocks | Contents |
|--------|----------|
| 0 | unused, kept for a boot block |
| 1 | the superblock |
| `inodestart` … | the inodes, 40 to a block |
| `bmapstart` … | the map of blocks: one tryte per block, 0 free and 1 used, 2187 to a block |
| `datastart` … | directories and files |

The superblock holds six words: `magic`, the trytes 84, 70, 83 (`TFS` in ASCII), so 32 157 278 481; `size`, the number of blocks; `ninodes`; `inodestart`; `bmapstart`; and `datastart`.

### Inodes

An inode is 18 words (54 trytes): `type` (0 free, 1 directory, 2 file, 3 device), `major`, `minor`, `nlink`, `size` (in trytes, which for a file are octets), 12 direct block numbers and one indirect block number. An indirect block holds 729 block numbers, so a file holds at most 741 blocks: 1 620 567 octets. Inode 0 is never used; inode 1 is the root directory.

### Directories

A directory is a file of entries of 27 trytes: an inode number (one word) and a name of 24 octets, padded with zeros. An entry with inode number 0 is free. Every directory begins with `.` and `..`; the root's `..` is itself. A directory's `nlink` counts its entry in its parent, its own `.`, and the `..` of each subdirectory.

### Data

Metadata (the superblock, inodes, block numbers, entry numbers) is made of words, so that the kernel reads a field with one `LW`. A file's data holds one octet in each tryte, as the Binary-in-Ternary model stores octets ([ADR-0008](0008-octet-per-tryte-binary-storage.md)). The kernel refuses with `EINVAL` a write from a program of a tryte outside 0 … 255.

### The kernel's side

- The block cache holds 32 blocks, each in a page of RAM that the disk reads into directly. It evicts the least recently used block that nobody holds.
- Every change is written through to the disk at once. There is no journal: a machine stopped in the middle of a call can leave the file system inconsistent.
- The driver waits for each transfer by reading `STATUS`. So a file-system call never sleeps, the non-preemptive kernel runs it to completion, and no lock is needed, as in MINIX's single-threaded file system server.

### Building disks

`mkfs`, in the `tos` crate, builds a file system from directories, files and devices, and writes it as a disk image ([spec §9.8](../../spec/09-platform.md#disk-images)). The system disk holds every program of `os/user/bin` in `/bin`, `/dev/console` (a device with major number 1), an empty `/tmp`, and the files of `os/root/`.

## Alternatives considered

### FAT

A table of clusters is simple to read, but has no inodes, links or permissions to grow into, and teaches less about Unix.

### ext2

Block groups, many inode fields and bitmaps are more than a teaching kernel needs, and its layout assumes octets.

### Store data as trytes, three octets in two trytes

Denser, but every `read` and `write` would have to pack and unpack. One octet per tryte keeps the kernel's copies plain, as programs already store octets.

### A bitmap of trits

A ternary map could hold three states per block. One tryte per block, 0 or 1, is easier to read in a disk image and costs one block of map for every 2187 blocks.

### A journal, as xv6 has

A log makes every call atomic across a crash. It doubles the writes and adds a module; TVM's disk never fails in the middle of a transfer, and the disk image can be rebuilt. It is left for later.

### Sleep while the disk works

The disk raises an interrupt when a transfer ends. Sleeping on it would let other processes run, but then two calls could meet in the middle of the file system, which would need locks on buffers and inodes. TVM finishes every transfer at once, so polling costs nothing there.

## Consequences

- The kernel and `mkfs` share the layout; the tests boot disks that `mkfs` builds, so a difference between them fails the tests.
- A crash can corrupt the file system, and there is no `fsck` yet.
- Names have at most 24 octets; longer ones are cut, as in xv6.
- Files have no owners or permissions: every process can read and write every file.
