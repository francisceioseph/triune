# ADR-0086: Owners, groups and modes, and a user called me

- **Status:** Accepted
- **Date:** 2026-12-22
- **Affects:** `os/kernel/`, `os/src/mkfs.rs`, the C library, `init`, `sh`, the utilities, [os/interface.md](../../os/interface.md)

## Context

Every process of Triune OS may read and change every file, and end every other process. One mistake in a shell removes `/bin`. Milestone M24 asks for owners, groups, modes and `umask`, with users in `/etc/passwd`. The format of [ADR-0085](0085-names-links-and-times.md) already has the fields.

The project owner delegated this phase and reviewed it afterwards.

## Decision

### Processes

A process has a real, an effective and a saved user, the same three for groups, and a `umask`. `fork` copies them. The first process starts as user 0, group 0, with `umask` 022. User 0, `root`, passes every check, except that it runs only files that somebody may run.

There are no supplementary groups.

> **Note.** There are 27 since [ADR-0125](0125-users-who-share-a-machine.md).

### Files

A new file belongs to the effective user and group of its maker, or to the group of its directory if that has the set-group-ID bit. Its mode is what the maker asked for, without the bits of `umask`. A symbolic link has mode 0777, which nothing checks.

One of the three classes of bits is checked, that of the owner, else of the group, else of the others:

| Action | Needs |
|--------|-------|
| go through a directory in a path, `chdir` | execute, on the directory |
| add, remove or rename a name | write and execute, on the directory |
| remove or rename a name in a directory with the sticky bit | also to own the file or the directory |
| `openat` | read, write or both, on the file, unless the call makes it |
| `execve` | execute, on the file |
| `fchmodat`, `utimensat` with a time | to own the file |
| `fchownat` | user 0; the owner may give the file to its own group |
| `kill` | the real or the effective user of the sender is the real or the saved one of the receiver |

`faccessat` answers for the real user, the others for the effective one. Checks are made when a file is opened, not when it is read or written.

A program with the set-user-ID or set-group-ID bit runs with the owner or the group of its file. A change of owner takes these bits away, and so does a `write` or a change of length by any user but 0. Writing through a shared mapping does not: only a file that others may write is concerned, and such a program is unsafe already.

### Calls

With Linux's numbers: `fchmod` (52), `fchmodat` (53), `fchownat` (54), `fchown` (55), `setregid` (143), `setgid` (144), `setreuid` (145), `setuid` (146), `umask` (166), `getuid` (174), `geteuid` (175), `getgid` (176) and `getegid` (177). `mkdirat` and `openat` use their mode.

### Users

`/etc/passwd` and `/etc/group` have the format of POSIX systems. The system disk has `root` (0) and `me` (1000), whose home is `/home/me`. Everything but `/home/me` belongs to `root`; `/tmp` has mode 1777.

`init` starts the session as the user that `/etc/autologin` names, in that user's home. Without the file, or if it names nobody, the session is `root`'s, as before. The system disk names `me`.

`su` runs a shell as another user. The second field of `/etc/passwd` is empty for both users: no password is asked. For a user with anything else in it, only `root` may use `su`.

> **Note.** So the modes protect from mistakes, and not from a person at the keyboard, who can start the machine with any disk anyway. Passwords need a function that is slow to guess, and a secret file for what it gives. They can come later without changing anything here.
>
> They came with [ADR-0093](0093-init-sessions-and-passwords.md), which also moves the choice of the user from `init` to `login`.

## Alternatives considered

### Keep the session as root

Nothing changes for a person, and the modes protect nothing. Taking `/etc/autologin` away gives this back.

### A login prompt at boot

It asks a question whose answer is always the same on a machine with one person and no passwords.

### Capabilities instead of modes, as in Capsicum or seL4

They limit a program, not a person, which fits today's threats better. They do not replace what POSIX asks for. They can be added on descriptors.

### Supplementary groups

With one person they have no use yet.

## Consequences

- A command that changes the system needs `su`. The kernel refuses it otherwise, with `EACCES` or `EPERM`.
- A script runs by its name only after `chmod +x`.
- `ls -l` shows the mode, the owner and the group. Scripts that read its columns change.
- Disks made with `mkfs::Fs` have programs and scripts with mode 0755 and other files with 0644, all of `root`.
