# The system interface of Triune OS

**Status:** Draft. Decided in [ADR-0028](../docs/adr/0028-triune-os-kernel.md), [ADR-0029](../docs/adr/0029-triune-os-file-system.md) [ADR-0041](../docs/adr/0041-environment.md) (the environment) [ADR-0042](../docs/adr/0042-file-calls-and-utilities.md) (renaming, links, access and truncation) [ADR-0044](../docs/adr/0044-clock-and-time.md) (clocks and the times of files) [ADR-0045](../docs/adr/0045-signals-and-process-groups.md) (signals and process groups), [ADR-0088](../docs/adr/0088-sessions-and-job-control.md) (sessions and job control) [ADR-0074](../docs/adr/0074-null-device-and-longer-arguments.md) (`/dev/null` and the limit of `execve`), [ADR-0092](../docs/adr/0092-utilities-regex-and-processes.md) (`/dev/processes`) [ADR-0077](../docs/adr/0077-errors-instead-of-panics.md) (the errors of paths and of the disk), [ADR-0078](../docs/adr/0078-writes-that-lose-nothing.md) (appending, writes that stop on the way, and holes), [ADR-0079](../docs/adr/0079-faults-are-signals.md) (faults), [ADR-0080](../docs/adr/0080-pages-when-touched.md) (memory), [ADR-0081](../docs/adr/0081-growing-stack.md) (the stack), [ADR-0082](../docs/adr/0082-mapped-memory-and-spawn.md) (mapped memory and `posix_spawn`) and [ADR-0083](../docs/adr/0083-shared-libraries.md) (shared libraries), [ADR-0113](../docs/adr/0113-one-lock-and-a-fair-scheduler.md) (harts and nice values) and [ADR-0117](../docs/adr/0117-the-network-in-the-kernel.md) (the network).

This document is normative for Triune OS, as `spec/` is for the machine: a program that follows it runs on any kernel that implements it. MUST, SHOULD and MAY are used as in [spec/README.md](../spec/README.md). How it compares with POSIX is in [posix.md](posix.md).

## 1. Programs

A program is a TRIUNE executable ([spec §12.6](../spec/12-objects-and-linking.md#126-executables)) linked at `0h3000000` (= 1162261467):

```bash
tld --exec --text 0h3000000 crt0.tob main.tob … -o prog
```

`execve` rejects an executable whose text starts below `0h3000000`, or whose data and bss end above `0h3400000`.

### Shared libraries

A program may use up to four shared libraries ([spec §12.6](../spec/12-objects-and-linking.md#shared-libraries)). The library `NAME` is the file `/lib/NAME`, linked between `0h3400000` and `0h3700000`:

| File | Base | Holds |
|------|------|-------|
| `/lib/libc` | `0h3400000` (= 1219657095) | the C library |
| `/lib/libtobjc` | `0h3500000` (= 1234006002) | the runtime of Triune Objective-C, the Foundation and `System` |
| `/lib/libkit` | `0h3600000` (= 1248354909) | the other library modules |
| `/lib/libtisa` | `0h3650000` (= 1251012114) | the modules about the machine itself ([ADR-0122](../docs/adr/0122-tisa-explorer-and-logic-lab.md)) |

`execve` maps them with the program. It fails with `ENOEXEC`, and the console says why, if one is not there, is no library, or has not the stamp that the program names. Each process has its own copy of a library's data. A file that is a library or a program in use cannot be written: `ETXTBSY`.

### Address space

| Addresses | Contents | Access in U |
|-----------|----------|-------------|
| below `0h3000000` | the kernel, RAM and devices | none |
| `0h3000000` (= 1162261467) … | the text segment | read, execute |
| from the constants base | the constants | read |
| from the data base, below `0h3400000` (= 1219657095) | the data segment, its bss, then the heap that `brk` grows | read, write |
| `0h3400000` … 1 262 703 815 | the shared libraries, each with its text, constants and data | as theirs |
| `0h3700000` (= 1262703816) … 1 549 148 327 | what `mmap` gives | as asked |
| 1 549 148 328 … 1 549 150 514 | a page that is never mapped | none |
| 1 549 150 515 … 1 549 681 955 | the stack: at most 243 pages of 2187 trytes, from the top down | read, write |
| `0h4000000` (= 1549681956) | the top of the stack | |

Any other access is a fault, signal 11 (`SIGSEGV`, §2).

A page is given when it is first touched, by the program or by a system call: zeros, or what the executable holds. After `fork` both processes see the memory as it was, and neither sees what the other writes. The kernel promises memory before it gives it: `fork`, `execve`, `brk`, `mmap`, `mprotect` and `pipe2` fail with `ENOMEM` if what every process may write does not fit, and touching memory that was given never fails for lack of it.

The stack grows when the program or a system call touches a page of its range below it, and never shrinks. If there is no memory for the new pages, the access is a fault, signal 11.

A page of the executable that the disk cannot read is signal 7 (`SIGBUS`) when it is touched.

### Start

A program starts at its entry in mode U with:

| Register | Value |
|----------|-------|
| `a0` | `argc` |
| `a1` | `argv`: the address of `argc` + 1 pointers of 8 octets each ([spec §11.2](../spec/11-c-abi.md#112-pointers)), the last 0 |
| `a2` | `envp`: the address just after `argv`'s last pointer, `envp` + 1 pointers of 8 octets each, the last 0 |
| `sp` | a multiple of 24, at or below `argv` |

The argument strings, and above them the environment's, each in the order of its array, are above `envp`, below `0h4000000`. Other registers are 0, those of real numbers too ([spec §13.4](../spec/13-ternary-reals.md#134-registers)). Descriptors 0, 1 and 2 are those the parent left open.

### Real numbers

A process may use the registers of real numbers at any time. Its first instruction of extension "F" turns them on, and until then they cost nothing. They belong to the process: `fork` copies them, a system call leaves them as they are, and what other processes do does not change them.

## 2. System calls

A program calls the kernel with `ECALL`, the call's number in `a5` and its arguments in `a0` … `a4`. The result comes back in `a0`; no other register changes.

- `mmap` has a sixth argument, in `t0`.
- Every argument and result is a word. A C `int`, `long`, `size_t` or pointer is passed as its value.
- A call that fails returns −*errno*, where *errno* is one of §4.
- The numbers are those of Linux's generic table. A call has Linux's meaning except where the table restricts it.

| `a5` | Call | Arguments | Result and restrictions |
|-----:|------|-----------|-------------------------|
| 17 | `getcwd` | buffer, size | the length of the path with its 0, as it is now, also after a rename; `ERANGE` if it does not fit, `ENOENT` if the directory was removed |
| 23 | `dup` | fd | the lowest free descriptor |
| 24 | `dup3` | fd, to, flags | `to`; flags is 0 or 524288 (`O_CLOEXEC`), or 16 777 216 (`O_CLOFORK`), or both, else `EINVAL`; `EINVAL` if fd is `to`, and `EBADF` for a `to` outside 0 … 80 |
| 25 | `fcntl` | fd, command, value | `F_DUPFD` (0), `F_DUPFD_CLOEXEC` (1030) and `F_DUPFD_CLOFORK` (1031) give the lowest free descriptor from value on, `EINVAL` for a value outside 0 … 80; `F_GETFD` (1) gives the sum of 1 (`FD_CLOEXEC`) if `execve` closes the descriptor, and 2 (`FD_CLOFORK`) if the child of `fork` does not get it, and `F_SETFD` (2) sets them; 5 to 7 and 36 to 38 are for [locks](#locks); `F_GETFL` (3) gives the access, `O_APPEND` and `O_NONBLOCK` of the open file, and `F_SETFL` (4) sets the last two, for every descriptor of it; any other command is `EINVAL` |
| 29 | `ioctl` | fd, request, arg | on the screen, `SCREEN_SIZE` and `SCREEN_CURSOR` (§3); on a terminal (§3): `TIOCGPGRP` (0x540F) writes the foreground group, `TIOCSPGRP` (0x5410) sets it, an `int` at arg; `TIOCGWINSZ` (0x5413) writes the window size, `TIOCSWINSZ` (0x5414) sets it, a `struct winsize` at arg; `TCGETS` (0x5401) writes the `struct termios`, `TCSETS` (0x5402) and `TCSETSW` (0x5403) set it, `TCSETSF` (0x5404) also drops unread input; `TCFLSH` (0x540B) with arg 0 or 2 drops unread input; else `ENOTTY` |
| 33 | `mknodat` | dirfd, path, mode, device | 0; makes a [fifo](#fifos) if the kind in mode is `0010000`, in octal, or an empty file if it is `0100000` or 0; `EPERM` for a device, `EINVAL` for another kind; the mode as in `mkdirat` |
| 34 | `mkdirat` | dirfd, path, mode | 0; the directory gets mode, without the bits of the `umask` |
| 35 | `unlinkat` | dirfd, path, flags | 0; flags 512 (`AT_REMOVEDIR`) removes an empty directory; other flags are `EINVAL` |
| 36 | `symlinkat` | target, newdirfd, new | 0; makes a symbolic link that holds the target, 1 … 1023 octets, which need not exist |
| 37 | `linkat` | olddirfd, old, newdirfd, new, flags | 0; `EPERM` for a directory; a symbolic link gets the name itself, unless flags is 1024 (`AT_SYMLINK_FOLLOW`); other flags are `EINVAL` |
| 38 | `renameat` | olddirfd, old, newdirfd, new | 0; replaces a file by a file, or an empty directory by a directory; `EINVAL` for `.`, `..`, or a directory moved below itself |
| 43 | `statfs` | path, address | 0; writes four `long`s: the blocks of 2187 octets of the disk, how many of them are free, its inodes, and how many of them are free |
| 44 | `fstatfs` | fd, address | as `statfs` |
| 46 | `ftruncate` | fd, length | 0; the file MUST be open for writing, else `EINVAL`; what it grows by is a hole, which reads as zeros |
| 48 | `faccessat` | dirfd, path, mode | 0 if the path exists and the *real* user may read (4), write (2) or run (1) it, a sum of these in mode, or 0; `EACCES`; `EINVAL` for a mode outside 0 … 7 |
| 49 | `chdir` | path | 0 |
| 50 | `fchdir` | fd | 0; `ENOTDIR` for what is not a directory |
| 52 | `fchmod` | fd, mode | 0; as `fchmodat` for an open file |
| 53 | `fchmodat` | dirfd, path, mode | 0; sets the 12 bits of the mode (*Owners and modes*, §3), following links; `EPERM` for a file of another user |
| 54 | `fchownat` | dirfd, path, uid, gid, flags | 0; sets the owner and the group, each unless it is −1, and takes the set-ID bits of a file away; only user 0 may, but an owner may give its file to its own effective group; else `EPERM`; flags 256 (`AT_SYMLINK_NOFOLLOW`) names a link itself |
| 55 | `fchown` | fd, uid, gid | 0; as `fchownat` for an open file |
| 56 | `openat` | dirfd, path, flags, mode | a descriptor; see §3; a file that it makes gets mode, without the bits of the `umask`; `ETXTBSY` for writing to a program that a process runs |
| 57 | `close` | fd | 0 |
| 58 | `vhangup` | | 0, for the effective user 0 only: a process of another user that opened the console, `/dev/screen` or `/dev/pointer` gets `EIO` from it from now on (§3) |
| 59 | `pipe2` | address of two `int`, flags | 0; flags may hold `O_CLOEXEC`, `O_CLOFORK` and `O_NONBLOCK` (§3); others are `EINVAL` |
| 61 | `getdents64` | fd, buffer, size | octets written: `struct linux_dirent64` records (§5) |
| 62 | `lseek` | fd, offset, whence | the new offset; `ESPIPE` for a pipe or a device, but 0 on `/dev/null` |
| 63 | `read` | fd, buffer, count | octets read; 0 at the end; on `/dev/pointer`, trytes (§3) |
| 67 | `pread64` | fd, buffer, count, offset | as `read`, from that octet of the file, and the place of the descriptor stays; `ESPIPE` for what has no places |
| 68 | `pwrite64` | fd, buffer, count, offset | as `write`, in the same way |
| 73 | `ppoll` | fds, nfds, timeout, sigmask, size | how many of the `struct pollfd`s at fds (§5), at most 64, are ready: `POLLIN` (1) and `POLLRDNORM` (64) when a read would not wait, `POLLOUT` (4) and `POLLWRNORM` (256) when a write of one octet, or of 512 to a pipe, would not. Asked or not, `POLLHUP` (16) says that a pipe has no writer or a master no slave any more, `POLLERR` (8) that a pipe has no reader, and `POLLNVAL` (32) that the descriptor is not open; `POLLOUT` never comes with `POLLHUP`. A negative one is passed over. It waits until one is, until the `struct timespec` at timeout passes, when it returns 0, or for ever if timeout is 0. Unless it is 0, the set of signals at sigmask, whose size MUST be 8, is blocked meanwhile instead of the process's own |
| 64 | `write` | fd, buffer, count | octets written, fewer than the count if something stops it on the way (§3); `EINVAL` for a tryte outside 0 … 255; on `/dev/screen`, trytes (§3) |
| 78 | `readlinkat` | dirfd, path, buffer, size | the octets of the target written, without a 0, cut at size; `EINVAL` for what is not a symbolic link |
| 79 | `newfstatat` | dirfd, path, address, flags | 0; writes `struct stat` (§5); flags 256 (`AT_SYMLINK_NOFOLLOW`) gives the link itself; other flags are `EINVAL` |
| 80 | `fstat` | fd, address | 0; writes `struct stat` (§5) |
| 81 | `sync` | | 0, once the disk holds every change made before the call |
| 82 | `fsync` | fd | 0, once the disk holds every change made before the call, what mappings wrote to the file included; `EINVAL` for a pipe or a device; `EIO` |
| 83 | `fdatasync` | fd | as `fsync` |
| 88 | `utimensat` | dirfd, path, times, flags | 0; sets the time of access to `times[0]` and that of the last change to `times[1]`, each to now if times is 0 or its `tv_nsec` is `UTIME_NOW` (1 073 741 823); the caller MUST own the file, else `EPERM`, or, for now only, be allowed to write to it, else `EACCES`; `UTIME_OMIT` (1 073 741 822) leaves it; a path of 0 means the file of the descriptor; flags 256 (`AT_SYMLINK_NOFOLLOW`) names a link itself |
| 93 | `exit` | status | does not return; ends the thread, and with the last one the process |
| 94 | `exit_group` | status | does not return; ends the process |
| 95 | `waitid` | type, id, info, options | 0; as `wait4`, for any child (type 0), the child id (1), or one of group id (2), 0 the caller's; options say what to wait for: 4 (`WEXITED`), 2 (`WSTOPPED`), 8 (`WCONTINUED`), at least one, and may add 1 (`WNOHANG`) and 16 777 216 (`WNOWAIT`), with which the news stay to be asked for again; writes the `siginfo_t` of `SIGCHLD` (§5) at info, all 0 if there is no news |
| 96 | `set_tid_address` | address | the thread's number; when the thread ends, the kernel puts 0 in the word at address and wakes one that waits there |
| 98 | `futex` | address, operation, value, timeout | see [Threads](#threads) |
| 101 | `nanosleep` | req, rem | 0, after at least `req`; rem is not written; `EINVAL` for a `tv_nsec` outside 0 … 999 999 999 |
| 103 | `setitimer` | which, new, old | 0; only `ITIMER_REAL` (0) and an interval of 0: `SIGALRM` at the first timer tick after the time; `struct itimerval` of four `long`s |
| 112 | `clock_settime` | clock, address | 0; sets clock 0 to a `struct timespec`, for the effective user 0 only, until the machine stops; `EINVAL` for another clock |
| 113 | `clock_gettime` | clock, address | 0; writes `struct timespec` (§5): clock 0 (`CLOCK_REALTIME`), the time since 1970-01-01 00:00:00 UTC, 1 (`CLOCK_MONOTONIC`), the time since the machine started, 2 (`CLOCK_PROCESS_CPUTIME_ID`), the time that the process ran, or 3 (`CLOCK_THREAD_CPUTIME_ID`), the time that the thread ran; `EINVAL` for any other clock |
| 114 | `clock_getres` | clock, address | 0; writes the time between two values of the clock, a `struct timespec`, unless address is 0 |
| 123 | `sched_getaffinity` | pid, size, address | 8, after writing 8 octets with a bit set for each hart; a process may run on all of them; `EINVAL` if size is less than 8 |
| 124 | `sched_yield` | | 0 |
| 129 | `kill` | pid, signal | 0; pid > 0 is a process, 0 the caller's group, −1 every process but 1, −*g* group *g*; signal 0 only checks that one exists; `EINVAL` outside 0 … 31, `EPERM` if none of them may get it: a process may signal those whose real or saved user is its real or effective one, and user 0 all |
| 131 | `tgkill` | process, thread, signal | 0; sends the signal to that thread |
| 132 | `sigaltstack` | new, old | 0; writes the `stack_t` (§5) at old and sets it from new, each unless it is 0; `EPERM` while a handler runs on it, `ENOMEM` for a size under 2048 (`MINSIGSTKSZ`), `EINVAL` for flags other than 0 and `SS_DISABLE` (2) |
| 133 | `rt_sigsuspend` | set, size | `EINTR`, once a handler has run, with set blocked meanwhile; size MUST be 8 |
| 134 | `rt_sigaction` | signal, act, oldact, size | 0; `struct sigaction` (§5); a handler MUST come with `SA_RESTORER` (0x04000000) and a restorer that calls `rt_sigreturn`; `EINVAL` for `SIGKILL` and `SIGSTOP`; size MUST be 8 |
| 135 | `rt_sigprocmask` | how, set, oldset, size | 0; how 0 blocks, 1 unblocks, 2 sets; `SIGKILL` and `SIGSTOP` cannot be blocked; size MUST be 8 |
| 136 | `rt_sigpending` | set, size | 0; writes the signals that wait because the process blocks them; size MUST be 8 |
| 137 | `rt_sigtimedwait` | set, info, timeout, size | waits for a signal of set, which the caller blocks, and takes it: returns its number, and writes its `siginfo_t` (§5) at info if that is not 0; `EAGAIN` after the `timespec` at timeout, if that is not 0; `EINTR` after a handler; size MUST be 8 |
| 139 | `rt_sigreturn` | | returns from a handler, through the frame the kernel left at `sp` |
| 140 | `setpriority` | which, who, nice | 0; sets how nice processes are: which 0 is the process who, 1 the group and 2 the user, and who 0 those of the caller; the value is brought into −20 … 19; `ESRCH` if there is none, `EPERM` for a process of another user, and `EACCES` for one that would be less nice, both unless the effective user is 0 |
| 141 | `getpriority` | which, who | 20 less the lowest nice value among them, so 1 … 40; the C library gives the value itself |
| 143 | `setregid` | gid, egid | 0; as `setreuid`, for the groups |
| 144 | `setgid` | gid | 0; as `setuid`, for the groups; it is the effective user 0 that may set any |
| 145 | `setreuid` | uid, euid | 0; sets the real and the effective user, each unless it is −1: the real one to the real or the effective one, and the effective one to any of the three, unless the effective user is 0; else `EPERM`. The saved user becomes the effective one if the real one is set, or if the effective one is set to another than the real one |
| 146 | `setuid` | uid | 0; user 0 sets all three; others the effective one, to the real or the saved one, else `EPERM` |
| 147, 149 | `setresuid`, `setresgid` | real, effective, saved | 0; sets the three users, or groups, each unless it is −1; unless the effective user is 0, each to one of the three that the process has, else `EPERM` |
| 148, 150 | `getresuid`, `getresgid` | three addresses | 0; writes the real, the effective and the saved one, an `unsigned int` each |
| 154 | `setpgid` | pid, pgid | 0; the caller or a child of it, 0 for the caller, joins group pgid of its session, 0 for its own id; `EPERM` if that session has no such group, or if the process leads a session or is in another; `EACCES` for a child that has run a program |
| 155 | `getpgid` | pid | the group of pid, 0 for the caller |
| 156 | `getsid` | pid | the session of pid, 0 for the caller |
| 157 | `setsid` | | the caller's id, which becomes that of a new session and a new group, without a terminal; `EPERM` if it is that of a group already |
| 158 | `getgroups` | count, address | how many other groups the process is in, which it writes as `gid_t` unless count is 0; `EINVAL` if they are more |
| 159 | `setgroups` | count, address | 0; the process is in these groups, at most 27, for the effective user 0 only |
| 160 | `uname` | address | 0; writes `struct utsname` (§5) |
| 165 | `getrusage` | who, address | 0; writes `struct rusage` (§5) for the process, who 0, or for the children it waited for and theirs, −1 |
| 166 | `umask` | mask | the last one; the bits of mask in 0777 are taken from the mode of what the process makes |
| 172 | `getpid` | | the process's id |
| 173 | `getppid` | | its parent's id, or 0 |
| 174, 175 | `getuid`, `geteuid` | | the real user, the effective user |
| 176, 177 | `getgid`, `getegid` | | the real group, the effective group |
| 178 | `gettid` | | the thread's number |
| 179 | `sysinfo` | address | 0; writes `struct sysinfo` (§5) |
| 198 | `socket` | domain, type, protocol | a new socket (§3): domain 1 (`AF_UNIX`) or 2 (`AF_INET`), else `EAFNOSUPPORT`; type 1 (`SOCK_STREAM`), or for the network also 2 (`SOCK_DGRAM`), else `ESOCKTNOSUPPORT`, with `SOCK_NONBLOCK` (2048), `SOCK_CLOEXEC` (524 288) and `SOCK_CLOFORK` (16 777 216) added; protocol 0, or for the network 6 with streams and 17 or 1 with datagrams, else `EPROTONOSUPPORT` |
| 199 | `socketpair` | domain, type, protocol, address of two `int` | 0; two sockets, connected; `EOPNOTSUPP` for the network |
| 200 | `bind` | fd, address, length | 0; makes the file that names the socket. `EADDRINUSE` if there is one of this name; `EINVAL` if the socket has a name or a connection. For the network see [The network](#the-network) |
| 201 | `listen` | fd, backlog | 0; a queue of 1 to 16 connections; `EDESTADDRREQ` without a name, but one of the network gets a free port |
| 203 | `connect` | fd, address, length | 0; waits while the queue is full, `EAGAIN` with `O_NONBLOCK`. `ECONNREFUSED` if nobody listens or it is not a socket; `EACCES` without the right to write to it; `EISCONN`; `EOPNOTSUPP` on one that listens. For datagrams, an address of domain 0 (`AF_UNSPEC`) takes the other side away |
| 204, 205 | `getsockname`, `getpeername` | fd, buffer | 0; writes the path of this side or of the other, with a 0 at its end, at most 109 octets; empty without a name. For the network 16; writes a `struct sockaddr_in`. `ENOTCONN` |
| 208 | `setsockopt` | fd, level, option, value | 0; the value itself, not its address. Of level 1, options 1 (`SO_DEBUG`), 2 (`SO_REUSEADDR`), 5 (`SO_DONTROUTE`), 6 (`SO_BROADCAST`), 9 (`SO_KEEPALIVE`) and 10 (`SO_OOBINLINE`) are kept and change nothing, and 7 (`SO_SNDBUF`) and 8 (`SO_RCVBUF`), at least 1, leave the buffers as they are; option 1 of level 6 (`TCP_NODELAY`) lets small segments go at once; else `ENOPROTOOPT` |
| 209 | `getsockopt` | fd, level, option, buffer | 0; for level 1 (`SOL_SOCKET`), an `int`: option 3 (`SO_TYPE`), 4 (`SO_ERROR`: for the network, the error that waits, which it takes away; else 0) 30 (`SO_ACCEPTCONN`), 38 (`SO_PROTOCOL`), 39 (`SO_DOMAIN`), those of `setsockopt`, with the room that there is for 7 and 8, and 1 for 18 (`SO_RCVLOWAT`) and 19 (`SO_SNDLOWAT`); three `int` for 17 (`SO_PEERCRED`), the process, user and group of the other side, for local sockets; for level 6, option 1; else `ENOPROTOOPT` |
| 210 | `shutdown` | fd, how | 0; nothing is read any more (0), or written (1), or both (2) |
| 211 | `sendmsg` | fd, message, flags | octets sent, as `write`; the message is six words (§5). Flags add 64 (`MSG_DONTWAIT`) and 16 384 (`MSG_NOSIGNAL`, no `SIGPIPE`); others are `EOPNOTSUPP` |
| 212 | `recvmsg` | fd, message, flags | octets received, as `read`. Flags add 64, 2 (`MSG_PEEK`, which leaves them there), 1 073 741 824 (`MSG_CMSG_CLOEXEC`) and 536 870 912 (`MSG_CMSG_CLOFORK`) |
| 242 | `accept4` | fd, flags | a socket connected to the first in the queue, for which it waits; flags may hold `SOCK_NONBLOCK`, `SOCK_CLOEXEC` and `SOCK_CLOFORK` |
| 214 | `brk` | address | the end of the heap, moved to the address if it can be; 0 asks for the end |
| 215 | `munmap` | address, length | 0; takes away the pages from the address, a multiple of 2187, on; those that are not there are no error |
| 220 | `clone` | flags, stack | the parent gets the child's id, the child 0. With flags 17 (`SIGCHLD`) and stack 0 it is `fork`. With 16657 (`CLONE_VM`, `CLONE_VFORK` and `SIGCHLD`) the child uses the parent's memory itself and starts with `sp` at stack, if it is not 0; the parent waits until the child ends or `execve` succeeds in it, or for `SIGKILL`. With 4 001 536 it makes a thread (see [Threads](#threads)). Other flags are `EINVAL` |
| 221 | `execve` | path, argv, envp | does not return on success; envp may be 0, an empty environment. `E2BIG` past the limit of §6; `ETXTBSY` for a file that is open for writing; `EACCES` for one that the caller may not run |
| 222 | `mmap` | address, length, protection, flags, fd, offset | the address of the mapping; see *Mapped memory* |
| 226 | `mprotect` | address, length, protection | 0; `ENOMEM` if some page is not there, `EACCES` to write to a shared file that was not open for writing |
| 227 | `msync` | address, length, flags | 0, once the shared files in the range are on the disk; `EINVAL` if a page of one holds a tryte outside 0 … 255; `MS_ASYNC` (1), `MS_INVALIDATE` (2) and `MS_SYNC` (4) do the same, and 1 and 4 together are `EINVAL` |
| 260 | `wait4` | pid, address of an `int`, options, rusage | the child's id; pid −1 is any child, 0 one of the caller's group, −*g* one of group *g*; options add 1 (`WNOHANG`), which returns 0 if there is no news, 2 (`WUNTRACED`) and 8 (`WCONTINUED`), which tell once of a child that stopped or went on; rusage MUST be 0 |
| 439 | `faccessat2` | dirfd, path, mode, flags | as `faccessat`; with flags 512 (`AT_EACCESS`), for the *effective* user; other flags are `EINVAL` |

Any other number returns `ENOSYS`.

> **Note.** `execve` returns `argc` in `a0` to the new program, so that the system call's result and the start state of §1 agree.

### Harts

Processes run on all harts at once ([ADR-0113](../docs/adr/0113-one-lock-and-a-fair-scheduler.md)). A system call is over for all of them when it returns: no process sees a part of what a call of another does, except where §3 says so.

Where more processes want to run than there are harts, they share them. A process that is nicer than another by *n* gets 1.25*ⁿ* times less. A process that waited runs soon after what it waited for has come. `fork` and `execve` keep the nice value, which is 0 for the first process.

### Threads

A process starts with one thread, whose number is the id of the process. More are made by `clone(flags, stack, number, tls, clear)`, with flags 4 001 536: `CLONE_VM`, `CLONE_FS`, `CLONE_FILES`, `CLONE_SIGHAND`, `CLONE_THREAD`, `CLONE_SYSVSEM`, `CLONE_SETTLS`, `CLONE_PARENT_SETTID` and `CLONE_CHILD_CLEARTID` of Linux ([ADR-0114](../docs/adr/0114-threads.md)). The new thread starts after the `ECALL` with the registers of the caller, but `a0` = 0, `sp` at stack and `tp` = tls. The caller gets its number, which is also in the word at number before the new thread runs. When the thread ends, the kernel puts 0 in the word at clear and wakes one that waits there. The addresses are multiples of 3.

The threads of a process share all but what is here: the registers, the blocked signals, the stack of `sigaltstack`, and the signals sent to one of them. They run on all harts at once, and each has a share as a process does.

`futex` lets threads wait on a word of memory, at a multiple of 3. The operation is one of these, plus 128 (`FUTEX_PRIVATE_FLAG`) if wanted, which changes nothing:

| Operation | Effect |
|-----------|--------|
| 0, `FUTEX_WAIT` | if the word is value, waits until a wake, or for the time of the `timespec` at timeout if that is not 0; `EAGAIN` if the word is not value |
| 1, `FUTEX_WAKE` | wakes up to value of those who wait on the word, the first ones first; returns how many |
| 9, `FUTEX_WAIT_BITSET` | as 0, until the time at timeout by the clock 1, or by the clock 0 with 256 (`FUTEX_CLOCK_REALTIME`) added |

No wake is lost between the look at the word and the wait. Waiting returns 0, `ETIMEDOUT`, or `EINTR` after a handler without `SA_RESTART`; who waited MUST look at the word again. A word is known by its place in memory, so processes that share it can wake each other.

A signal sent to a process acts on one of its threads that does not block it. If all block it, it is pending for the process. A fault, and `SIGPIPE`, is sent to the thread that causes it. Stopping, going on and ending are of the whole process. `execve`, `exit_group` and a signal that ends the process end its other threads first; `execve` leaves one, with the id of the process as its number. The child of `fork` has one thread, a copy of the caller.

### Mapped memory

`mmap` puts whole pages of 2187 trytes in the memory of the process:

- The protection is a sum of 1 (`PROT_READ`), 2 (`PROT_WRITE`) and 4 (`PROT_EXEC`), or 0 for no access. A page that can be written or executed can be read. A page is never both written and executed: 2 and 4 together are `ENOTSUP`.
- The flags are `MAP_SHARED` (1) or `MAP_PRIVATE` (2), and may add `MAP_ANONYMOUS` (32), for zeros instead of a file, and `MAP_FIXED` (16), to use the address given, a multiple of 2187, in place of what is there. Without it the address is ignored, and the kernel takes the lowest that is free. Any other flag is `EINVAL`.
- The file MUST be a file, else `ENODEV`, open for reading, and for writing too if it is shared and written, else `EACCES`. The offset is a multiple of 2187, and the mapping MUST end within the largest file, else `EINVAL`. The descriptor may be closed after the call.

What a process writes to a **private** mapping is its own. Whether it sees what others write to the file later is not specified.

What is written to a **shared** mapping is seen by every process that maps the same file, or that got the mapping from `fork`, and by `read`; and what `write` writes is seen in the mapping. It is on the disk after `msync`, `munmap`, `execve` or the end of the process. A tryte outside 0 … 255 MUST NOT be left in a file: its page is not written to the disk.

Touching a page past the end of the file, or one that the disk cannot read or has no room for, is signal 7 (`SIGBUS`). The rest of the file's last page is zeros, and what is written there is lost. A file that some process maps shared and may write cannot be run: `ETXTBSY`.

> **Note.** A page is as large as a block of the disk, and a block holds an octet in each tryte, as memory does. So a file is mapped as it is, with nothing converted.

### Signals

Signals 1 … 31 have Linux's numbers. A signal sent to a process is pending until the process returns to mode U without blocking it, and then acts:

- its handler runs, on the process's stack, or with `SA_ONSTACK` (0x08000000) on the one of `sigaltstack` if there is one, with the signal in `a0`, `ra` at the restorer and, unless `SA_NODEFER`, the signal blocked; `SA_RESETHAND` restores the default after it;
- or its default action ends the process, except for `SIGCHLD`, `SIGURG`, `SIGWINCH` and `SIGCONT`, which do nothing more, and for `SIGSTOP`, `SIGTSTP`, `SIGTTIN` and `SIGTTOU`, which stop it.

A **stopped** process does not run, and other signals wait, until `SIGCONT`, which continues it even if it ignores or blocks that signal, or `SIGKILL`, which ends it. `SIGCONT` takes away pending signals that stop, and they take it away. `SIGTSTP`, `SIGTTIN` and `SIGTTOU` do not stop an **orphaned** group: one where no process has a parent in another group of its session. When the end of a process orphans a group with a stopped process, that group gets `SIGHUP`, then `SIGCONT`. Process 1 never stops. The parent gets `SIGCHLD` when a child ends, stops or goes on; not for the last two with `SA_NOCLDSTOP` (1). If it ignores `SIGCHLD` or has `SA_NOCLDWAIT` (2) on it, its children go to process 1 when they end, and it does not wait for them.

With `SA_SIGINFO` (4) the handler gets the address of a `siginfo_t` (§5) in `a1`, and that of the kernel's frame in `a2`.

The frame holds every register, and `rt_sigreturn` brings them back. Those of real numbers are in it only if the process uses them: they take 156 trytes more on the stack. A handler that is the first to use them leaves the process as if it had not.

A signal that acts wakes a call that waits. A `read` or a `write` that had moved something returns what it moved. Otherwise the call starts again if no handler ran, as after a stop: `nanosleep` and `ppoll` then end when they would have. After a handler, `read`, `write` and `wait4` start again if it has `SA_RESTART` (0x10000000), and return `EINTR` if not; `nanosleep`, `ppoll` and `rt_sigsuspend` always return `EINTR`. Writing to a pipe that no one reads sends `SIGPIPE`. `fork` keeps the handlers, the blocked set, the group and the session, and `execve` makes every handled signal default again, keeping ignored ones ignored; `fork` keeps the stack of `sigaltstack` too, and `execve` forgets it. The first process is in group 1 and session 1.

A **fault** is an exception that a process raises ([spec §7.4](../spec/07-privileged.md#74-traps-and-causes)), other than `ECALL`. It is a signal of that process:

| Exception | Signal |
|-----------|--------|
| *illegal-instruction* | 4, `SIGILL` |
| *breakpoint* | 5, `SIGTRAP` |
| *instruction-address-misaligned*, *load-address-misaligned*, *store-address-misaligned*, *invalid-octet* | 7, `SIGBUS` |
| *integer-divide-by-zero* | 8, `SIGFPE` |
| every access fault and page fault | 11, `SIGSEGV`; 7, `SIGBUS`, for a page of the executable that the disk cannot read, or of a mapped file that is not there |

If the process has a handler for it and does not block it, the handler runs; when it returns, the instruction runs again. Otherwise, also if it ignores or blocks the signal, the kernel says why on the console and the signal ends the process. A process whose stack has no room for the handler ends too, with `SIGSEGV`: so a stack that overflows can be caught only with `SA_ONSTACK`.

### Wait status

`wait4` writes the status as Linux does: (*code* mod 256) × 256 for a process that called `exit(code)`, or the signal's number for one that a signal ended. For one that stopped it is *signal* × 256 + 127, and 65 535 for one that went on.

## 3. Files

Paths are octet strings of at most 1023 octets, and names have at most 255; a longer path or name is `ENAMETOOLONG`. An element that something follows, a `/` included, MUST name a directory, else `ENOTDIR`; one that does not exist is `ENOENT`. Nothing can be made in a directory that was removed: `ENOENT`. A path that does not begin with `/` is relative to the working directory. A call that has a dirfd looks from its directory instead, unless it is −100 (`AT_FDCWD`): `EBADF` if it is not open, `ENOTDIR` if it is no directory. An absolute path does not look at it.

`openat` takes these flags, as Linux defines them:

| Flag | Value | Meaning |
|------|------:|---------|
| `O_RDONLY`, `O_WRONLY`, `O_RDWR` | 0, 1, 2 | the access |
| `O_CREAT` | 64 | create a file that does not exist |
| `O_EXCL` | 128 | with `O_CREAT`, fail with `EEXIST` if it exists |
| `O_NOCTTY` | 256 | a terminal does not become that of the caller's session |
| `O_TRUNC` | 512 | empty a file opened for writing |
| `O_APPEND` | 1024 | each `write` goes to the end of the file, wherever the offset is, and leaves the offset after it |
| `O_NONBLOCK` | 2048 | on a pipe, a terminal, a master or `/dev/pointer`, a `read` or `write` that would wait gives `EAGAIN`, or what it has moved; it belongs to the open file, as `O_APPEND` does |
| `O_DIRECTORY` | 65536 | fail with `ENOTDIR` unless it is a directory |
| `O_NOFOLLOW` | 131072 | fail with `ELOOP` if the last element is a symbolic link |
| `O_CLOEXEC` | 524288 | `execve` closes the descriptor |
| `O_CLOFORK` | 16777216 | the child of `fork` does not get the descriptor |

A call that needs a block that the disk cannot read or write fails with `EIO`.

A `read` or a `write` that something stops on the way, such as an error, a full disk or a signal, gives the octets it moved before that. It gives the error only if it moved none.

A `write` past the end of a file, after `lseek`, leaves a **hole** between them: it reads as zeros, and whole blocks of it take no room on the disk.

A directory can be opened only for reading.

### Owners and modes

Each file has an owner, a group and a mode of 12 bits ([ADR-0086](../docs/adr/0086-owners-and-modes.md)). A process has a real, an effective and a saved user, the same three for groups, up to 27 more groups ([ADR-0125](../docs/adr/0125-users-who-share-a-machine.md)), and a `umask`, which `fork` and `execve` keep. The first process has user 0, group 0 and `umask` 022. A user or a group is a number in 0 … 4 294 967 294.

| Octal | Bit |
|------:|-----|
| `0400`, `0200`, `0100` | the owner may read, write, execute |
| `0040`, `0020`, `0010` | so may the group |
| `0004`, `0002`, `0001` | so may the others |
| `4000` | a program runs with the file's owner as its effective and saved user |
| `2000` | the same for the group; in a directory, what is made there gets the group of the directory, and a new directory also this bit |
| `1000` | in a directory, a name can be removed or renamed only by the owner of the file, that of the directory, or user 0: else `EPERM` |

The effective user has the owner's three bits if the file is its own; else, if the file has its effective group or one of the 27, the group's; else the others'. User 0 may do everything, but executes only a file that somebody may. What the bits do not allow is `EACCES`:

- reading, writing or both, when `openat` opens a file that is there; a descriptor keeps what it was opened for;
- executing a directory, to go through it in a path or to make it the working directory;
- writing and executing a directory, to make, remove or rename what is in it;
- writing a directory that moves to another one;
- executing a file, for `execve`.

A new file belongs to the effective user and group of its maker, but for the bit `2000` above. The mode of a symbolic link is `0777`, and nothing asks for it. A `write`, `ftruncate` or `O_TRUNC` by any user but 0 takes the bits `4000` and `2000` of a file away.

`/dev/console`, `/dev/screen` and `/dev/pointer` belong to the user of the session, with mode `0600`. `login` sees to that, and takes them with `vhangup` from those who had them before. `/etc/shadow` has the passwords; `!` as that of `root` says that whoever asks first, with `su`, may choose it.

### Symbolic links

A **symbolic link** holds a path, its target, which takes its place when a path goes through it: from the root if it begins with `/`, else from the directory that holds the link ([ADR-0085](../docs/adr/0085-names-links-and-times.md)).

- Every element of a path but the last is followed. So is the last, and one with a `/` after it, except by `unlinkat`, `renameat`, `linkat`, `readlinkat`, `symlinkat`, `mkdirat`, and by `openat` with both `O_CREAT` and `O_EXCL`, which act on the link itself.
- `openat` with `O_CREAT` makes the file that a link names, if it is not there.
- A path that goes through more than 8 links fails with `ELOOP`, and one that grows past 1023 octets with `ENAMETOOLONG`.

### Times

Each file has three times: `st_mtime` changes when its data does, or a directory's entries; `st_ctime` when that or anything else about the file does, such as its links; and `st_atime` when it is read, but only if it is not after the other two, or is a day old.

### The disk when the machine stops

The machine may stop at any moment ([ADR-0084](../docs/adr/0084-a-journal.md)). When it starts again, the file system is as it was after some call: each call before that one has happened whole, and nothing after it.

- What a `write` of more than 26 244 octets writes may be there in part, up to one of its blocks.
- After `fsync`, `fdatasync`, `sync` or `msync` with `MS_SYNC` has returned 0, nothing before it is lost. The kernel also puts changes on the disk when no process can run, when the machine stops because the first process ended, and once a change is 5 seconds old.
- An error of the disk on writing shows as `EIO` from `fsync`. While the disk takes no changes, calls that change files may fail with `EIO`.

### The console

`/dev/console` is the device with major number 1. What this section says of it is true of the slave of a [pseudo-terminal](#pseudo-terminals) too, except where that section says otherwise. Its **line discipline** follows a `struct termios` (ADR-0047), which `TCGETS` gives and `TCSETS` sets. The layout and the numbers are Linux's:

| Octets | Field | |
|-------:|-------|-|
| 0–3 | `c_iflag` | `ICRNL` (0o400): a carriage return arrives as a new line. `BRKINT`, `INPCK`, `ISTRIP`, `INLCR`, `IGNCR` and `IXON` are kept, and change nothing |
| 4–7 | `c_oflag` | `OPOST` (1) and `ONLCR` (4) are kept, and change nothing: output is never changed, and the host's terminal starts a line on a new line |
| 8–11 | `c_cflag` | kept, and changes nothing |
| 12–15 | `c_lflag` | `ISIG` (1), `ICANON` (2), `ECHO` (0o10); `ECHOE`, `ECHOK`, `ECHONL` and `IEXTEN` are kept, and change nothing |
| 16 | `c_line` | 0 |
| 17–35 | `c_cc[19]` | `VINTR` 0, `VQUIT` 1, `VERASE` 2, `VKILL` 3, `VEOF` 4, `VTIME` 5, `VMIN` 6, `VSUSP` 10; a character of 0 is disabled |

At boot, `c_iflag` is `ICRNL|IXON|IUTF8`, `c_oflag` is `OPOST|ONLCR`, `c_cflag` is `CS8|CREAD|B38400`, and `c_lflag` is `ISIG|ICANON|ECHO|ECHOE|ECHOK|IEXTEN`. The characters are Ctrl-C (3), Ctrl-\\ (28), delete (127), Ctrl-U (21), Ctrl-D (4) and Ctrl-Z (26), with `VTIME` 0 and `VMIN` 1.

The line discipline takes each octet as it arrives:

- with `ICRNL`, a carriage return (13) becomes a new line (10);
- with `ISIG`, `VINTR`, `VQUIT` or `VSUSP` drops the line being typed, echoes `^C`, `^\` or `^Z` and a new line if `ECHO` is set, and sends `SIGINT`, `SIGQUIT` or `SIGTSTP` to the **foreground group**, which `TIOCSPGRP` sets;
- with `ICANON`, `VERASE` or backspace (8) erases an octet, or with `IUTF8` a whole character of UTF-8, and the columns that it took ([ADR-0096](../docs/adr/0096-text-is-utf-8.md)), and `VKILL` the line; `VEOF` on an empty line is the end of input, and the end of the host's input is the same.

With `ECHO`, input is echoed when a program waits for it, and input typed ahead when it is read.

A read in **canonical** mode (`ICANON`) returns at most one line, up to and including its new line. In **noncanonical** mode each octet can be read once it has arrived, and `VMIN` and `VTIME` say how long a read waits, in tenths of a second:

| `VMIN` | `VTIME` | A read returns |
|-------:|--------:|----------------|
| 0 | 0 | what has arrived, perhaps nothing |
| 0 | *t* | once one octet arrives, or after *t* tenths with nothing |
| *m* | 0 | once *m* octets arrive, or the size asked if smaller |
| *m* | *t* | once *m* octets arrive, or *t* tenths after the last one; it waits for the first without a limit |

Every read returns early at the end of the host's input, or when a signal acts (§2).

The console is the terminal of one **session** at a time (ADR-0088), or of none, as at first:

| Request | Value | Does |
|---------|------:|------|
| `TIOCSCTTY` | 0x540E | gives a free console to the session that the caller leads, if it has no terminal, with the caller's group in the foreground; else `EPERM` |
| `TIOCNOTTY` | 0x5422 | the leader gives it up |
| `TIOCGSID` | 0x5429 | writes the session, an `int` |

`TIOCGPGRP`, `TIOCSPGRP`, `TIOCNOTTY` and `TIOCGSID` are `ENOTTY` for a process of another session, and `TIOCSPGRP` is `EPERM` for a group that is not in the session. When the leader ends or gives the console up, the foreground group gets `SIGHUP`, then `SIGCONT`.

A process of the session that is not in the foreground group is in the **background**. If it reads, its group gets `SIGTTIN`; `EIO` if it ignores or blocks that signal. If it sets the modes or the foreground group, drops the input, or writes while `c_lflag` has `TOSTOP` (0400), its group gets `SIGTTOU`; it may go on if it ignores or blocks that signal. In an orphaned group both are `EIO`.

The console has a **window size**, which `TIOCGWINSZ` gives as a `struct winsize` of 8 octets: four `unsigned short`s, `ws_row`, `ws_col`, `ws_xpixel` and `ws_ypixel`, the last two 0. It comes from the console's `ROWS` and `COLUMNS` ([spec §9.8](../spec/09-platform.md#console)), read at boot and at each timer interrupt; a register that reads 0 gives 24 rows or 80 columns. When the size changes, from the host or by `TIOCSWINSZ`, the foreground group gets `SIGWINCH` (ADR-0046).

A process that leads a session without a terminal gets the first one that it opens without `O_NOCTTY`, if no session has it. `/dev/tty`, the device with major number 5, is the terminal of the caller's session; opening it is `ENXIO` if there is none.

### Pseudo-terminals

A **pseudo-terminal** (ADR-0089) has two sides. The **slave** is a terminal as the console is. The **master** is its keyboard and its screen: what is written to it is typed, and what the slave shows is read from it.

- Opening `/dev/ptmx`, the device with major number 6, makes one and gives its master. There are at most 8; one more is `ENOSPC`.
- `TIOCGPTN` (0x80045430) on the master writes the number *n* of the slave, an `int`. The slave is `/dev/pts/`*n*, the device with major number 7 and minor number *n*. Opening it is `EIO` without a master, and `EACCES` unless the effective user is 0 or the one that opened the master.
- `TIOCGWINSZ`, `TIOCSWINSZ` and `TCGETS` … `TCSETSF` work on both sides, and `TIOCGPGRP` on the master of any session. A slave starts with 24 rows and 80 columns.
- With `OPOST` and `ONLCR`, a new line that the slave writes is read as a carriage return and a new line.
- A slave holds 512 octets typed and 1024 shown. A write waits while they are full, but an octet that sends a signal always goes in. What is echoed while there is no room is lost.
- A read of the master waits for something shown, and gives `EIO` once every slave that was open has closed and nothing is left.
- When the last descriptor of the master closes, the leader of the session gets `SIGHUP`, and the foreground group `SIGHUP`, then `SIGCONT`. From then on, reading the slave gives 0, and writing to it is `EIO`.

### The null device

`/dev/null` is the device with major number 4 (ADR-0074). A read gives 0, the end of the file; a write takes any trytes and gives the count; `ppoll` finds it always ready.

### The processes

`/dev/processes` is the device with major number 8 ([ADR-0092](../docs/adr/0092-utilities-regex-and-processes.md)). It gives a line of text for each process, of these fields with one blank between them:

| Field | Meaning |
|-------|---------|
| 1–4 | the process, its parent, or 0, its group and its session |
| 5–8 | the real and the effective user, the real and the effective group |
| 9 | the terminal of the session: *n* for `/dev/pts/`*n*, 8 for the console, −1 for none, written `-1` |
| 10 | the state: `R` it runs or could, `S` it waits, `D` it waits for the disk, `T` it is stopped, `Z` it ended, and its parent has not waited for it |
| 11 | when it began, in milliseconds since the machine started |
| 12 | how long it ran, in milliseconds |
| 13 | the pages of its address space, 0 once it ended |
| 14 | how nice it is, −20 … 19 |
| 15 | the number of the hart where it runs, or ran last |
| 16 | how many system calls it made ([ADR-0121](../docs/adr/0121-traces-counters-and-samples.md)) |
| 17, 18 | its page faults: those that did not read the disk, and those that did |
| 19, 20 | the blocks of the disk that it read and wrote |
| 21 | how often it waited for something |
| 22 | how often another process took its place while it could have gone on |
| 23 | the name of its program, at most 15 octets, up to the end of the line; it may have blanks, and a new line in it is written `?` |

A read gives as many whole lines as fit, and 0 after the last; `EINVAL` if not even one fits. A write is `EINVAL`, and the mode of the file on the system disk lets nobody try.

### Traces

`/dev/trace` is the device with major number 10 ([ADR-0121](../docs/adr/0121-traces-counters-and-samples.md)). Opening it makes a trace, which ends when its last descriptor is closed. There are at most 4; one more is `EBUSY`. The mode of the file on the system disk lets everyone read it.

`ioctl` with the number of a process, or 0 for the caller, follows that process and the children that it makes from then on:

| Request | Records |
|---------|---------|
| `TRACE_CALLS` (0x7501) | its system calls, its signals and its end |
| `TRACE_SAMPLES` (0x7502) | where it is, each time the timer interrupts its program, 50 times a second; and its end |

A process may be followed for both. It is `ESRCH` if there is no such process, `EBUSY` if another trace follows it, and `EPERM` unless the caller's effective user is 0, or is the real, effective and saved user of the process, whose three groups are alike. When a process runs a set-user-ID or set-group-ID program and so gets the rights of another, the trace leaves it, unless `root` opened the trace.

`read` gives whole records of 184 octets, as many as there are and fit; `EINVAL` if not one fits. It waits for the first, and gives 0 once the trace has followed a process and none is left. A record is `struct trace_record` of `<sys/trace.h>`:

| Octets | Meaning |
|--------|---------|
| 0–7 | the time, in microseconds since the machine started |
| 8–15 | how long a call took, or −1 if it does not return |
| 16–19, 20–23 | the process and the thread |
| 24–27 | the kind: 1 a call, 2 a signal, 3 a sample, 4 an end, 5 records that were lost |
| 28–31 | the number of the call or the signal; the wait status of an end, or −1 if the trace left the process as above; how many were lost |
| 32–71 | five numbers of 8 octets: the arguments of a call; of a signal its sender, 0 for the kernel, and 1 if a handler catches it; of a sample `pc` and `ra` |
| 72–79 | the result of a call |
| 80–83, 84–87 | the lengths of two texts |
| 88–183 | the texts, one after the other, each at most 48 octets: the paths of a call, or what `read` or `write` moved; of a sample, the name of the program |

A trace holds 99 records. If a call finds no room, the process waits for it after the call. The other kinds do not wait, and those that find no room are counted in a record of kind 5.

### The screen and the pointer

`/dev/screen`, major number 2, and `/dev/pointer`, major number 3, give programs the screen and the pointer of the full platform ([spec §9.8](../spec/09-platform.md#screen), ADR-0055). Unlike other files, they read and write **trytes**, not octets: a count is in trytes, and the data are words.

The screen shows a framebuffer of `WIDTH` × `HEIGHT` pixels that the kernel keeps in the last pages of RAM. A pixel is a tryte: 729*r* + 27*g* + *b*, each channel in −13 … 13. A `write` to `/dev/screen` is a **list of commands**, each an operation word and its arguments, one word each. It draws on the screen only: no command names an address.

| Operation | Command | Arguments | Does |
|----------:|---------|-----------|------|
| 0 | `SCREEN_END` | | ends the list before its end |
| 3 | `SCREEN_FILL` | *x*, *y*, *w*, *h*, *color*, *weight* | fills a rectangle |
| 4 | `SCREEN_COPY` | *sx*, *sy*, *w*, *h*, *x*, *y*, *weight* | copies a rectangle of the screen to (*x*, *y*); the two may overlap |
| 5 | `SCREEN_GLYPH` | *w*, *h*, *x*, *y*, *fg*, *bg*, then the mask | draws a mask of *w* × *h* trits, nine to a tryte, padded to a whole word: 1 as *fg*, −1 as *bg*, 0 leaves the pixel |
| 6 | `SCREEN_IMAGE` | *w*, *h*, *x*, *y*, *weight*, then the pixels | copies *w* × *h* pixels, row by row, padded to a whole word, to (*x*, *y*) |
| 7 | `SCREEN_CLIP` | *x*, *y*, *w*, *h* | cuts the commands after it in the list at the edges of a rectangle of the screen; another `SCREEN_CLIP` takes its place |

- Rectangles are cut at the edges of the screen, or of the last `SCREEN_CLIP`. It cuts where a command draws, and not what `SCREEN_COPY` reads. Each list starts with the whole screen. A *weight* *k* in 0 … 27 blends: each channel becomes (*k* × *new* + (27 − *k*) × *old*) / 27, rounded to the nearest; 27 replaces the pixel.
- `write` returns the count, or `EINVAL` at the first command that is not in the table, has a weight outside 0 … 27 or a color outside a tryte, a glyph of more than 19 683 trits, or an image wider than 2187 pixels, or that ends after the list does. The commands before it have drawn. A count or an address that is not a multiple of 3 is `EINVAL`.

`ioctl` on `/dev/screen`:

| Request | Value | arg |
|---------|------:|-----|
| `SCREEN_SIZE` | 0x7401 | the kernel writes two words: the width and the height |
| `SCREEN_CURSOR` | 0x7402 | two words, the hot spot's column and row, then the cursor's mask of 29 trytes: 16 × 16 trits, 1 white, −1 black, 0 clear; a null arg hides the cursor |

The kernel moves the cursor so that its hot spot follows the pointer.

A `read` of `/dev/pointer` waits for an event, then gives as many whole events as fit: each is five words, 15 trytes: the kind (1 move, 2 press, 3 release, 4 wheel), the column, the row, the button (1 left, 2 middle, 3 right; for the wheel, 1 away and −1 toward) and the buttons held (trit *n* − 1 for button *n*). A count under 15 is `EINVAL`. The kernel keeps 64 events; when they are full, a move replaces the last move, and anything else drops the oldest event.

`<sys/screen.h>` names the operations, the requests and the structures, and `<poll.h>` gives `poll`, which waits for the console and the pointer at once.

### Pipes

A pipe holds 2100 octets. A write of at most 512 (`PIPE_BUF`) waits until it fits whole, so those of several writers do not mix. A read waits while it is empty and a writer is open, and returns 0 once it is empty and every writer has closed it. A write waits while it is full and, once every reader has closed it, sends `SIGPIPE` to the writer and returns `EPIPE`.

### Fifos

A **fifo** is a pipe with a name: an inode of type 6, which `mknodat` makes. Its octets are never on the disk. `open` for reading waits until somebody opens it for writing, and the other way around. With `O_NONBLOCK` the first returns at once, and the second gives `ENXIO` if nobody has it open for reading. `O_RDWR` never waits. From then on it is as a pipe. What nobody read is gone when the last end closes.

### Locks

`fcntl` locks a range of the octets of a file, as advice: `read` and `write` do not look at it. Value is the address of a `struct flock` (§5). A lock is shared (`F_RDLCK`, 0), which many may have on the same octets, or exclusive (`F_WRLCK`, 1). The descriptor MUST be open for reading for the first and for writing for the second, else `EBADF`. `F_UNLCK` (2) takes locks away, also from a part of what was locked.

| Command | Effect |
|---------|--------|
| 5, `F_GETLK` | writes a lock that would be in the way in place of the one given, or `F_UNLCK` as its type |
| 6, `F_SETLK` | locks, or gives `EAGAIN` if one is in the way |
| 7, `F_SETLKW` | waits until none is; `EDEADLK` if it would wait for a process that waits for this one, maybe through others |
| 36 to 38, `F_OFD_GETLK`, `F_OFD_SETLK`, `F_OFD_SETLKW` | the same with locks of the open file; `l_pid` MUST be 0, and no circle is looked for |

A lock of a process goes when it closes any descriptor of the file, or ends; `fork` does not hand it on, and `execve` keeps it. A lock of an open file goes with its last descriptor. The system has 81 locks, else `ENOLCK`.

### Sockets

A **socket** (ADR-0098) joins two processes with a stream of octets each way. It is made with `socketpair`, or with `socket` and then `connect` on one side and `bind`, `listen` and `accept4` on the other. Each way is a pipe as above: `read` and `write` do to it what they do to a pipe, and `ENOTCONN` before there is a connection.

- An address is a `struct sockaddr_un`: `sun_family` (2 octets, 1) and a path of 1 to 108 octets, which ends at a 0 or at the length given.
- `bind` makes a file of type socket, with the mode `0777` less the umask. `open` gives `ENXIO` for it. It stays when the socket closes, until `unlinkat`.
- `connect` does not wait for `accept4`. What it writes waits too.
- The descriptors that `sendmsg` sends go with the first octet of the message, of which there MUST be one. They are open files, as after a `dup`. At most 8 go at once, and none may be a socket: `EINVAL`. In the whole system 32 messages with descriptors may be on their way, else `ETOOMANYREFS`.
- One call never takes octets from before a message with descriptors and from the message itself. `recvmsg` puts them in the lowest free descriptors. Those without room, and all of them in a plain `read`, are closed; `recvmsg` says so.
- When one side closes, the other reads what is left and then 0, and a write gives `EPIPE`.

### The network

A socket of domain 2, `AF_INET`, reaches programs of this machine and of others on the same cable ([ADR-0117](../docs/adr/0117-the-network-in-the-kernel.md)). An address is a `struct sockaddr_in` of 16 octets: `sin_family` (2 octets, 2), `sin_port` (2) and `sin_addr` (4), both with the most significant octet first, and 8 octets that are ignored. A shorter one is `EINVAL`.

- **Addresses.** Station *N* has 10.0.0.*N* in a network of 256 (of 2²⁴ if *N* > 254), until `/dev/network` says otherwise. 127.0.0.1, and all that begin with 127, are this machine. 0.0.0.0 is any address of this machine in `bind`, and 127.0.0.1 in `connect` and `sendmsg`. A machine without a cable has only those of 127.
- **Ports.** `bind` gives `EADDRNOTAVAIL` for an address of another machine, `EACCES` for a port under 1024 unless the effective user is 0, and `EADDRINUSE` for one that a socket without a peer has. Port 0, and a call that needs a port before `bind`, take a free one of 49152 to 65535. Connections that remain from an earlier program do not keep a port from being bound.
- **Streams** are TCP. `connect` waits for the answer; with `O_NONBLOCK` it gives `EINPROGRESS`, `ppoll` says `POLLOUT` when it is known, and `SO_ERROR` what it was. It is `ECONNREFUSED`, `ETIMEDOUT`, `EHOSTUNREACH` if no machine has the address, or `ENETUNREACH` if there is no way to it. A connection counts for `accept4` when both sides know of it.
- **A stream ends** with 0 from `read` once the other side closed or shut down its way, and with `ECONNRESET`, once, if it was broken; then `write` gives `EPIPE` and `SIGPIPE`. `close` returns at once: what was written still goes, for as long as the machine runs. If the program closes with octets that it has not read, the other side gets `ECONNRESET`.
- **Datagrams** are UDP, of at most 1472 octets, else `EMSGSIZE`. They may get lost, also inside the machine if nobody reads. `connect` fixes the other side, until it is called with an address of domain 0: the socket hears no other, and gets `ECONNREFUSED` if no program has the port. A `recvmsg` with too little room loses the rest and says 32 (`MSG_TRUNC`).
- **Echoes** are datagrams of protocol 1. What is sent MUST be a question of ICMP, type 8 and code 0, of at least 8 octets, else `EINVAL`; the system fills in its sum and its identifier. What is received is the answer, with its header.
- Both directions of a stream, and what waits to be received as datagrams, have 8748 octets of room. In the system there may be 54 ends, those that remain after `close` included; one more is `ENOBUFS`.
- A tryte outside 0 … 255 is `EINVAL`, as in a file. Descriptors cannot go through the network: `EINVAL`.

`/dev/network` is the device with major number 9. Reading it gives text, whole lines as many as fit:

```text
station 1 address 10.0.0.1/24 gateway 0.0.0.0 received 12 sent 15 lost 0
tcp 10.0.0.1 9000 10.0.0.2 49154 established 1000 0 0
```

The first line begins with `none` in place of `station` without a cable; it counts frames. Each other line is an end: the protocol, address and port of this side and of the other (0 for any or none), the state, the user, and the octets that wait to be read and to be acknowledged. Writing `address A.B.C.D/N`, or that and ` gateway A.B.C.D`, in one call, sets the address of the machine, how many bits of it the network has, and the machine that passes on what goes elsewhere. It is `EINVAL` if it makes no sense and `ENODEV` without a cable.

## 4. Errors

| *errno* | Name | | *errno* | Name |
|--------:|------|-|--------:|------|
| 2 | `ENOENT` | | 20 | `ENOTDIR` |
| 3 | `ESRCH` | | 21 | `EISDIR` |
| 4 | `EINTR` | | 22 | `EINVAL` |
| 5 | `EIO` | | 23 | `ENFILE` |
| 6 | `ENXIO` | | 25 | `ENOTTY` |
| 7 | `E2BIG` | | 24 | `EMFILE` |
| 8 | `ENOEXEC` | | 27 | `EFBIG` |
| 9 | `EBADF` | | 28 | `ENOSPC` |
| 10 | `ECHILD` | | 29 | `ESPIPE` |
| 11 | `EAGAIN` | | 32 | `EPIPE` |
| 12 | `ENOMEM` | | 34 | `ERANGE` |
| 13 | `EACCES` | | 36 | `ENAMETOOLONG` |
| 19 | `ENODEV` | | 95 | `ENOTSUP` |
| 14 | `EFAULT` | | 38 | `ENOSYS` |
| 17 | `EEXIST` | | 39 | `ENOTEMPTY` |
| 26 | `ETXTBSY` | | 40 | `ELOOP` |
| 88 | `ENOTSOCK` | | 92 | `ENOPROTOOPT` |
| 93 | `EPROTONOSUPPORT` | | 94 | `ESOCKTNOSUPPORT` |
| 95 | `EOPNOTSUPP` | | 97 | `EAFNOSUPPORT` |
| 98 | `EADDRINUSE` | | 106 | `EISCONN` |
| 107 | `ENOTCONN` | | 109 | `ETOOMANYREFS` |
| 89 | `EDESTADDRREQ` | | 90 | `EMSGSIZE` |
| 99 | `EADDRNOTAVAIL` | | 101 | `ENETUNREACH` |
| 104 | `ECONNRESET` | | 105 | `ENOBUFS` |
| 110 | `ETIMEDOUT` | | 111 | `ECONNREFUSED` |
| 113 | `EHOSTUNREACH` | | 114 | `EALREADY` |
| 115 | `EINPROGRESS` | | 16 | `EBUSY` |
| 35 | `EDEADLK` | | 37 | `ENOLCK` |
| 1 | `EPERM` | | 75 | `EOVERFLOW` |

## 5. Structures

Every field is binary, stored as octets, least significant first ([spec §11.1](../spec/11-c-abi.md#111-data-types)).

`struct stat`, 64 octets:

| Octets | Field | Type | Value |
|-------:|-------|------|-------|
| 0–7 | `st_dev` | `unsigned long` | 1, or 0 for a pipe |
| 8–15 | `st_ino` | `unsigned long` | the inode number |
| 16–19 | `st_mode` | `unsigned int` | the kind, in octal, `0040000` for a directory, `0100000` for a file, `0120000` for a symbolic link, `0020000` for a device, `0010000` for a pipe or a fifo, `0140000` for a socket; and the mode of §3; a pipe without a name has `0600`, and a socket without a name `0777` |
| 20–23 | `st_nlink` | `unsigned int` | the links |
| 24–31 | `st_size` | `long` | the size in octets |
| 32–39 | `st_mtime` | `long` | the seconds since 1970-01-01 00:00:00 UTC of the last change of the file's data, or of a directory's entries |
| 40–43 | `st_uid` | `unsigned int` | the owner; of a pipe, the effective user that asks |
| 44–47 | `st_gid` | `unsigned int` | the group, in the same way |
| 48–55 | `st_atime` | `long` | the last time that it was read (§3) |
| 56–63 | `st_ctime` | `long` | the last change of anything about the file |

`struct linux_dirent64`, a multiple of 8 octets: `d_ino` (8 octets), `d_off` (8, the offset of the next entry), `d_reclen` (2, the record's length), `d_type` (1: 4 directory, 8 file, 10 symbolic link, 2 device, 1 fifo, 12 socket, 0 if the inode cannot be read), then the name and a 0.

`struct flock`, 24 octets: `l_type` (2 octets), `l_whence` (2: 0 from the start, 1 from the place of the descriptor, 2 from the end), `l_pid` (4, `int`, who has the lock, or −1 if an open file does), `l_start` (8, `long`) and `l_len` (8, `long`: 0 to the end however the file grows, and less than 0 the octets before).

`struct sigaction`, 32 octets: the handler (8, 0 `SIG_DFL`, 1 `SIG_IGN`), the flags (8), the restorer (8) and the mask (8); a set of signals holds signal *s* in bit *s* − 1 of its first 4 octets.

`siginfo_t`, 128 octets, which a handler with `SA_SIGINFO` gets; what is not named is 0:

| Octets | Field | Content |
|-------:|-------|---------|
| 0–3 | `si_signo` | the signal |
| 8–11 | `si_code` | 0 (`SI_USER`) from `kill`, 128 (`SI_KERNEL`) from the kernel; for `SIGCHLD`, 1 the child called `exit`, 2 a signal ended it, 5 it stopped, 6 it went on; 1 for a fault |
| 16–19 | `si_pid` | who sent it, or the child |
| 20–23 | `si_uid` | the real user of that process |
| 24–27 | `si_status` | for `SIGCHLD`: the code of `exit`, or the signal |
| 32–39 | `si_addr` | for a fault: the address |

`stack_t`, 16 octets: the lowest address (8), the flags (4: 1 `SS_ONSTACK` while a handler runs on it, 2 `SS_DISABLE` if there is none) and the size in trytes (4).

`struct timespec`, 16 octets: `tv_sec` (8, `long`) and `tv_nsec` (8, `long`, 0 … 999 999 999).

`struct pollfd`, 8 octets: `fd` (4, `int`), `events` (2, `short`) and `revents` (2, `short`), which `ppoll` writes.

The message of `sendmsg` and `recvmsg` is not octets but six words: the address and the size of a buffer, the address of an array of `int` and how many descriptors it holds, flags, and the address of a `struct sockaddr_in` or 0. `recvmsg` takes in the fourth the room of the array, and writes there how many came, and in the fifth 8 (`MSG_CTRUNC`) if some were closed for want of room, or 32 (`MSG_TRUNC`) if a datagram was. The last word says where a datagram goes, 0 for the other side of `connect`; `recvmsg` writes there where one came from. For a stream or a local socket `sendmsg` gives `EISCONN` unless it is 0, and `recvmsg` leaves it alone.

`struct rusage`, 144 octets: the time that the processor worked for the process, in its program and in the kernel, at 0–15 (`ru_utime`, a `struct timeval`: seconds and microseconds, `long`), the page faults that did not read the disk at 64–71 (`ru_minflt`, `long`) and those that did at 72–79 (`ru_majflt`), the blocks that it read from the disk at 88–95 (`ru_inblock`) and wrote at 96–103 (`ru_oublock`), how often it waited at 128–135 (`ru_nvcsw`), and how often another process took its place at 136–143 (`ru_nivcsw`), each a `long`; the rest is 0.

`struct sysinfo`, 112 octets: `uptime` in seconds (0–7), `totalram` (32–39), the memory that programs may use, `freeram` (40–47), `bufferram` (56–63), the pages of programs that no process runs, which are free when they are wanted, `procs` (80–81), the processes, and `mem_unit` (104–107), the trytes of the unit of memory: 2187. The rest is 0.

`struct utsname`: six fields of 65 octets, `sysname`, `nodename`, `release`, `version`, `machine` and `domainname`.

## 6. Limits

| Limit | Value |
|-------|------:|
| processes | 32 |
| threads, of all processes | 81 |
| regions of the memory of a process | 81 |
| open descriptors per process | 81 |
| open files in the system | 243 |
| locks on parts of files | 81 |
| pseudo-terminals | 8 |
| sockets | 64 |
| ends of the network | 54 |
| octets in the strings of the arguments and the environment of `execve`, their 0s included, and 8 for the pointer to each (`ARG_MAX`) | 8 192 |
| octets in a path, and in a symbolic link | 1 023 |
| octets in a name | 255 |
| symbolic links that one path goes through | 8 |
| octets in a file | 1 163 882 034 |
| ticks of the timer between preemptions | 20 000 |

## 7. The first process

The kernel runs `/bin/init` as process 1, with no descriptors open. When process 1 ends, the machine stops ([spec §9.10](../spec/09-platform.md#services)) with its exit code, or 128 + the signal that ended it. A process whose parent ends becomes a child of process 1.

`/etc/inittab` says what `/bin/init` runs ([ADR-0093](../docs/adr/0093-init-sessions-and-passwords.md)), a line for each program: `TERMINAL::ACTION:PROGRAM [ARGUMENT...]`, with blanks between the arguments and no quotes. Lines that are empty or begin with `#` say nothing.

| Action | Meaning |
|--------|---------|
| `sysinit` | runs before the lines that follow it, which wait for its end |
| `once` | runs once |
| `respawn` | runs again when it ends |
| `last` | when it ends, the machine stops, with its exit code or 128 + the signal |

Each program leads a session, whose terminal is `/dev/TERMINAL`; without one, it reads `/dev/null` and writes to the console. Without a line `respawn` or `last` there is one more, `console::last:/bin/sh`.

`SIGTERM` to process 1 stops the machine with exit code 0. Before the machine stops, `init` sends `SIGTERM` and `SIGCONT` to every other process, and `SIGKILL` to those that remain after 2 seconds.
