# ADR-0093: init, sessions and passwords

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** `init`, `/etc/inittab`, `login`, `passwd`, `halt`, `su`, `/etc/shadow`, `crypt` in the C library, [os/interface.md §7](../../os/interface.md#7-the-first-process)

## Context

`init` writes `/etc/motd`, starts one shell and ends with it. It starts no service, never a second session, and leaves the processes that outlive the shell to the moment the machine stops. [ADR-0086](0086-owners-and-modes.md) gave files owners, but no passwords: they "need a function that is slow to guess, and a secret file for what it gives. They can come later". [Milestone M25](../architecture/roadmap.md#m25-posix-by-measure) asks for services, orphans, sessions that start again, and a login.

POSIX says nothing about any of this but `crypt`.

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

### What init runs

`/etc/inittab` has a line for each program: `TERMINAL::ACTION:PROGRAM [ARGUMENT...]`. It is the format of System V as BusyBox has it, where the second field, the run levels, is empty.

| Action | init |
|--------|------|
| `sysinit` | runs it, and waits for its end before what follows |
| `once` | runs it |
| `respawn` | runs it again each time it ends; after 5 seconds, if it ended within a second or so |
| `last` | runs it, and stops the machine when it ends, with its status |

Every program is the leader of a session. One with a terminal, a name in `/dev`, has it as its controlling terminal and its three descriptors. One without reads `/dev/null` and writes to the console. `init` waits for every child, so an orphan leaves nothing when it ends. A line that is wrong is reported and passed over. Without a `respawn` or a `last`, or without the file, `init` adds `console::last:/bin/sh`, so that nobody is locked out.

**The system disk has one line,** `console::last:/bin/login -a`. So `exit` still stops the machine with the status of the shell, which `tos run`, its tests and Log Out of the Workspace need. With `respawn` in place of `last`, the machine asks who comes next.

### How the machine stops

`SIGTERM` to process 1 stops it with status 0. `halt` sends it, and only `root` may. Whether by `halt` or by a `last` that ended, `init` sends `SIGTERM` and `SIGCONT` to every process, waits for them up to 2 seconds, and sends `SIGKILL` to those left. Until now they were cut off in the middle.

### Who comes in

`login` asks for a name and a password, writes `/etc/motd`, and becomes the user's shell. The keyboard cannot end it. It says `Login incorrect` alike for a wrong name and a wrong password. `login -a` takes the user of `/etc/autologin` without asking (ADR-0086).

`su` asks for the password of the other user, unless `root` runs it. `passwd` changes one, after asking for the old one; `root` changes all, and `passwd -d` takes one away.

**Without a password nothing is asked.** The system disk has none, for `root` nor for `me`: the machine belongs to whoever has the disk. One command changes that.

### What is kept

The second field of `/etc/passwd` is `x`, and `/etc/shadow`, which only `root` reads, has what `crypt` makes of the password: the method `$5$` of Linux, SHA-256 again and again. `passwd` writes a new file and renames it, so there is always a whole one. A password made on Linux works here.

`passwd` asks for 1000 rounds, the fewest that `$5$` allows. They take 25 million instructions, a fifth of a second on TVM on the author's computer and 25 seconds of the time of the machine without `--realtime`. The usual 5000 would take a second.

## Alternatives considered

### A service manager with dependencies

`systemd`, `launchd` or `runit` start programs when others need them, keep their output and give each its rights. There is no service on this system yet, and nothing to learn from a manager of nothing. A later milestone may take the place of `/etc/inittab` when there are some.

### Start the session again on the system disk

It is what a Unix machine does. Then `exit` in `tos run` would ask for a name, and only `halt` as `root` would give the terminal back. An emulator is a program, and people expect `exit` to end it.

### A function that also needs much memory

`scrypt`, `bcrypt` and `yescrypt` are harder to guess with special hardware. `$5$` needs only one small function, and can be compared with the libraries of Linux. The `$5$` in front lets another method come.

### Port the function too

The roadmap says of the network that code for cryptography should be ported and not written here. The reasons are secrets that leak through time or through mistakes nobody sees. `crypt` has neither secret keys nor a peer, and is 200 lines whose result either is that of Linux or is not: 85 passwords of 1 to 80 letters, with salts of 1 to 16, gave what OpenSSL gives. The rule stands for keys and protocols.

## Consequences

- `init` is about 270 lines of C, still without a library, and no longer knows about users.
- Booting to the prompt and out takes 7% more instructions, for `login` is one more program to run.
- The password protects the running machine only: the disk is a file of the host.
- There is no source of random numbers, so the salt comes from the clock. It has to be new, not secret. A device for random numbers is for the network of M30 to ask for.
- Three programs are new: `halt`, `login` and `passwd`. `passwd` and `su` have the set-user-ID bit, and open `/dev/null` on the descriptors that the caller closed.
