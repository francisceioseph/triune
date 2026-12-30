# ADR-0126: Measure POSIX by the edition of 2024, with os-test

- **Status:** Proposed
- **Date:** 2026-12-30
- **Affects:** `os/kernel/`, the C library, `tos::mkfs`, `os/tests/`, [os/interface.md](../../os/interface.md), [os/posix.md](../../os/posix.md)

## Context

[Milestone M25](../architecture/roadmap.md#m25-posix-by-measure) wants a measure of POSIX that is not our own. [os-test](https://sortix.org/os-test/) is a public suite for POSIX.1-2024, under the ISC license. Its harness reaches each system over ssh, and builds the tests there.

The first run showed what the kernel and the C library lacked. Most of it was missing, not wrong. Some of it needed decisions: what of the edition of 2024 the system takes in, and what it leaves out.

## Decision

### The measure

**A copy of the suite is in the repository**, in `os/tests/os-test`, without two of its suites: `include` and `namespace` look at headers only, and are nine tenths of its size. Our harness, `os/tests/os_test.rs`, compiles each test on the host with `tricc`, runs them on machines with one hart, and judges what each writes as os-test does.

**A list says which tests are not good**, `os/tests/os_test/known.txt`. `cargo test` fails if a test gets worse, and also if one gets better and the list was not changed. `os/posix.md` shows the counts, and the same test compares them.

A test for which Triune OS lacks a function has no program. It counts against the share. One that os-test itself does not rate does not count.

### Calls that are new

They have the numbers and the meaning of Linux, but for `statfs`, whose record is our own.

- **Locks on parts of files**: `fcntl` with `F_GETLK`, `F_SETLK` and `F_SETLKW`, for a process, and with `F_OFD_…`, for an open file, which the edition of 2024 added. They are advice. There are 81 in the system. Who would wait for ever in a circle gets `EDEADLK`; this is not looked for with the locks of open files.
- **Fifos**: inodes of type 6, made by `mknodat`, which makes no devices. The utility `mkfifo` is in TObjC. `open` waits for the other end, outside of the steps of the journal.
- `pread64`, `pwrite64`, `waitid`, `clock_settime`, `clock_getres`, `getresuid`, `setresuid` and their kin for groups, `statfs` and `fstatfs`.
- **`O_CLOFORK`** and its relatives: `fork` does not hand on such a descriptor.

A process may have 81 open files, and not 32: os-test uses descriptors up to 70. The system has 243.

`clock_settime` lasts until the machine stops, since the clock of the platform cannot be set.

### What is left out

- Complex numbers, message queues, asynchronous input and output, the interfaces of System V, and `<ndbm.h>`: few programs want them, and each is a subject of its own.
- `dlopen`: libraries have fixed addresses ([ADR-0083](0083-shared-libraries.md)).
- Ending a thread from outside, and mutexes that outlive their thread or lend priority ([ADR-0114](0114-threads.md)).
- `crypt` with DES. It protects nobody today.
- `getentropy`: the machine has no source of chance, and a function that pretends would be worse than none.
- An octet that is no UTF-8 matches a `.`, against os-test: [ADR-0096](0096-text-is-utf-8.md) has it so, for programs that must read any file.

## Alternatives considered

### Fetch the suite when the tests run

The repository would be 3 MB smaller. The tests would need the network, against the rule of [ADR-0072](0072-programs-from-elsewhere.md), and what they measure could change under us.

### Compare the share only

One number says less: a test that gets better would hide one that gets worse.

### Compile the tests on Triune OS

Its `cc` takes a small C ([ADR-0124](0124-a-small-c-on-triune-os.md)), which most of the tests are beyond.

### Name every option as set, and do nothing

A function that is there and does nothing raises the share, and misleads programs. So `setsockopt` still refuses `SO_LINGER` for a stream of the network, and `pthread_mutexattr_setrobust` says `ENOTSUP`.

## Consequences

- The share is a fact in the repository, and each change shows what it did to it.
- `cargo test` takes about a minute more, and the repository has 3300 small files that are not ours. They are never edited, but for one line that `os/tests/os_test/README.md` names.
- The kernel's table of open files grows, and each process has 81 places in place of 32.
- A disk with a fifo cannot be read by an older kernel.
- An improvement needs a change of the list and of a table. That is on purpose.
