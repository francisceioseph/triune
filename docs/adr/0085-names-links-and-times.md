# ADR-0085: Longer names, larger files, symbolic links and three times

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** `os/kernel/` (`fs.c`, `sysfile.c`), `os/src/mkfs.rs`, the C library, the utilities, [os/interface.md](../../os/interface.md)

## Context

The file system of [ADR-0029](0029-triune-os-file-system.md) keeps names of at most 24 octets, files of at most 741 blocks, no symbolic links, and one time for each file. POSIX.1-2017 asks for names of 255 octets on XSI systems, for symbolic links, and for three times: the last access, the last change of the data, and the last change of the inode. Milestone M24 changes the disk's format for the journal ([ADR-0084](0084-a-journal.md)), and these come with it.

The next step gives files owners and modes. Their fields are part of this format, so that it changes once.

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

### Inodes

The magic becomes the trytes 84, 70, 53 (`TF5`, 20 534 663 811). An inode is 25 words (75 trytes), 29 to a block:

| Words | Field |
|------:|-------|
| 0 | `type`: 0 free, 1 directory, 2 file, 3 device, 4 symbolic link |
| 1, 2 | `major`, `minor` |
| 3 | `nlink` |
| 4 | `size` |
| 5 | `mode`: the twelve permission bits of POSIX |
| 6, 7 | `uid`, `gid` |
| 8, 9, 10 | `atime`, `mtime`, `ctime`, in seconds since 1970 |
| 11 … 22 | 12 direct block numbers |
| 23 | the indirect block |
| 24 | the double indirect block, which holds the numbers of 729 indirect blocks |

A file has at most 12 + 729 + 729² = 532 182 blocks, more than the largest disk.

### Directories

A directory is made of whole blocks, and each block of **records** that fill it. A record is:

| Trytes | Field |
|-------:|-------|
| 0 … 2 | the inode number, 0 for a record in use by no name |
| 3 | the length of the record in trytes, a multiple of 3 |
| 4 | the length of the name, 1 … 255 |
| 5 | 0 |
| 6 … | the name |

A record may be longer than its name needs; the rest is free, and a new name takes it. A name that goes gives its room to the record before it in the block, or, if it is the first, leaves its number 0. The records `.` and `..` come first, as before.

A program that reads a directory while names come and go sees each name that stays once. An offset into a directory is where a record begins; one that no longer does moves on to the next record that does.

### Symbolic links

A symbolic link holds its target as a file holds its data, 1 to 1023 octets. The kernel follows links in every element of a path but the last. For the last it follows them too, except in the calls that name the link itself: `unlinkat`, `renameat`, `linkat`, `readlinkat`, `symlinkat`, `mkdirat`, `newfstatat` with `AT_SYMLINK_NOFOLLOW`, and `openat` with `O_NOFOLLOW` or with `O_CREAT` and `O_EXCL`. A path that goes through more than 8 links fails with `ELOOP`.

`openat` with `O_CREAT` makes the file that a link points to, if it is not there. A `/` after a link follows it.

A path has at most 1023 octets, and an expanded one too.

### Times

| Time | Changes when |
|------|--------------|
| `atime` | data is read, but only if it is not after `mtime` and `ctime`, or is a day old |
| `mtime` | data is written, or an entry of a directory changes |
| `ctime` | `mtime` or anything else in the inode changes |

The rule for `atime` is that of Linux (*relatime*). It tells whether a file was read since it changed, and spares a write for most reads.

### Calls

`symlinkat` (36), `readlinkat` (78) and `newfstatat` (79) join, with Linux's numbers. `struct stat` grows from 40 to 64 octets: `st_uid`, `st_gid`, `st_atime` and `st_ctime`.

## Alternatives considered

### Entries of a fixed length of 258 trytes

As simple as today's, but 8 to a block: `/bin` would take 7 blocks instead of 1.

### A tree or a hash of names, as in ext4

For directories of thousands of files. The system disk has 729 inodes.

### Extents instead of block numbers

A run of blocks takes two words. It needs an allocator that finds runs, and a tree when a file has many. Block numbers are what the teaching material shows.

### Short links in the inode, as in ext2

It spares a block and a read for most links. It is one more rule for the kernel, `mkfs` and the checker.

### Follow no links in the kernel

A library could. Then two programs could see two files under one path.

## Consequences

- Disks of the format `TF4` cannot be used; `tos run` keeps them under another name.
- The size of a directory is a multiple of 2187.
- Every program that removes or copies trees must decide about links: `rm`, `mv` and `cp -r` act on the link, `cp` alone on the file.
