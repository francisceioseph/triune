# ADR-0078: Append at the end, say what a write that stops has written, and give files holes

- **Status:** Proposed
- **Date:** 2026-12-21
- **Affects:** [os/interface.md](../../os/interface.md) §2 and §3, the kernel and the C library of Triune OS

## Context

Three ways to write lost data, or refused what POSIX allows:

- `O_APPEND` moved the offset to the end of the file once, when it was opened. Two programs that appended to one file wrote over each other: `11111` and `222` left `22211`.
- A `write` of 5000 octets to a pipe that a signal stopped gave `EINTR`, after 2100 octets had gone in. A program that tried again sent them twice.
- A `write` after an `lseek` past the end of the file gave `EINVAL`. Linkers, archivers and databases write so.

## Decision

- **Append.** The open file keeps `O_APPEND`, and each `write` first moves the offset to the end. The kernel does not switch processes inside a call about a file ([ADR-0029](0029-triune-os-file-system.md)), so nothing comes between the two. After `open`, the offset is 0, as on Linux.
- **What was written counts.** A `read` or a `write` that something stops on the way gives the octets it moved; the error comes only if there were none. A `write` that would pass the largest size of a file writes what fits.
- **Holes.** A `write` past the end leaves a hole. Its whole blocks have the number 0 in the inode or the indirect block, and take no room; they read as zeros. `ftruncate` to a larger size makes a hole too, where it wrote zeros. The format of the disk does not change: 0 was already "no block".
- **The rest of the last block.** A file that was made shorter keeps its old octets there. When it grows past its end without writing them, the kernel fills the rest of that block with zeros first. It does so when the file grows and not when it shrinks, so files that older kernels made shorter are right too.
- **`calloc`** gives `NULL` and `ENOMEM` when the count times the size does not fit in `size_t`. It gave a block that was too small.

## Alternatives considered

### Write the zeros

A gap would be filled with real zeros, as `ftruncate` did. It needs no case in the reader. But a file with one octet at 1 500 000 would take 686 blocks, and the time to write them.

### `EFBIG` for a write that does not all fit

It was so. POSIX asks for the part that fits, and `EFBIG` for the next.

## Consequences

- Programs that keep a log in one file can share it.
- A program must look at what `write` gives back. `TOFile` and `<stdio.h>` already do.
- Copying a file with `cp` fills its holes.
- A disk can now be full when a program writes inside a file, in a hole, and not only at its end.
