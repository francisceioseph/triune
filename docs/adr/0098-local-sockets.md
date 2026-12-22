# ADR-0098: Join programs with local sockets, two pipes to a connection

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** [os/interface.md](../../os/interface.md) §2, §3 and §4, the kernel, the C library, `ls`, `find`, `test`, `tar`

## Context

A program can talk to its children and to those before and after it in a pipeline. It cannot find a program that runs already, and that is what a window server is to its clients. Milestone [M27](../architecture/roadmap.md#m27-a-desktop-of-many-programs) asks for local sockets, and for descriptors to go through them, so that two programs can share memory.

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

**`AF_UNIX`, streams only.** `socket`, `socketpair`, `bind`, `listen`, `accept4`, `connect`, `getsockname`, `getpeername`, `getsockopt`, `shutdown`, `sendmsg` and `recvmsg`, with the numbers that Linux gives them.

**A connection is two of the kernel's pipes**, one each way. A socket holds the end that reads of one and the end that writes of the other. So waiting, `poll`, `O_NONBLOCK` and signals are those of pipes.

**A name is a file of a new type**, number 5 in an inode. `bind` makes it, `connect` finds the socket by the inode and needs the right to write to it, and only `unlink` takes it away. There are no names outside the file system.

**`connect` does not wait for `accept`.** It makes the socket of the other side and puts it in the queue, at most 16 long. The client may write at once. It waits only while the queue is full.

**Descriptors hang on the pipe** at the octet that they came with. A read stops before the first octet that has some, so they come with their own message or before it, and never after. At most 8 go in a message, and 32 messages with descriptors are on their way in the whole system.

**A socket cannot go through a socket.** `sendmsg` gives `EINVAL`.

**The kernel takes a record of five words** in `sendmsg` and `recvmsg`: a buffer, its size, an array of descriptors, their count, and flags. The C library makes it from `struct msghdr`, and joins several buffers into one.

**`SO_PEERCRED`** says which process, user and group is on the other side, as it was at `connect` or `listen`.

## Alternatives considered

### Named pipes

`mkfifo` gives a way to find a program, but every client would write to the same pipe, and the server would need one more for each to answer. Nothing says who writes.

### Message ports, as in Mach

NeXTSTEP was built on them, and rights to a port are what descriptors are here. A second way for programs to talk, beside files, would need its own calls to wait, and no program from elsewhere would use it.

### To let sockets through, with a collector of cycles

A socket that is on its way through itself is never closed. Linux looks for such cycles from time to time, and that code has had faults that let a user into the kernel. Nothing here needs it.

### Datagrams and `SOCK_SEQPACKET`

Records with borders would spare the window server a length before each message. A length is a word. They can come when a program asks for them.

## Consequences

- A connection takes two pages of memory, promised when it is made, and `ENOMEM` comes at `connect`.
- Programs that share memory open a file, take its name away, and send its descriptor ([ADR-0082](0082-mapped-memory-and-spawn.md)).
- `ls -l` shows `s`, `find -type s` finds sockets, and `test -S` knows them. `open` of one gives `ENXIO`.
- The end of a program that nobody accepted, or that ended without reading all, looks like the end of a file. `ECONNRESET` does not come.
- There are no sockets of a network. M30 can put them behind the same calls.
