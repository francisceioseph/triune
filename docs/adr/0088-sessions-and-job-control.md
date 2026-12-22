# ADR-0088: Sessions, job control, and calls that start again

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** [os/interface.md](../../os/interface.md) §2, §3 and §5, the kernel, the C library, `System`, `init`, `sh`

## Context

[ADR-0045](0045-signals-and-process-groups.md) gave Triune OS signals and process groups, and left three things out: signals that stop a process, sessions, and calls that start again after a handler. Milestone M25 asks for them: Ctrl-Z, `fg` and `bg` in the shell, and later a terminal in a window, which needs a session of its own. Programs of others expect them too. kilo, the first port, needed a change because a call that a signal interrupted did not start again.

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

### Stopping

- `SIGSTOP`, `SIGTSTP`, `SIGTTIN` and `SIGTTOU` stop a process by default, and `SIGCONT` continues it, as POSIX says. A stopped process takes no other signal until then, except `SIGKILL`.
- An **orphaned** group, in which no process has a parent in another group of the session, is not stopped by the last three: nobody would continue it. When the end of a process orphans a group with a stopped process, the group gets `SIGHUP` and `SIGCONT`.
- `wait4` tells of children that stopped or went on, with `WUNTRACED` and `WCONTINUED`, and accepts groups.
- Process 1 never stops.

### Sessions

- `setsid` starts a session. The console belongs to one session at a time, which its leader takes with `TIOCSCTTY`. When the leader ends, the foreground group gets `SIGHUP` and `SIGCONT`, and the console is free.
- Only the foreground group may read the console. Another group of the session that reads gets `SIGTTIN`. One that changes the terminal, or writes to it with `TOSTOP`, gets `SIGTTOU`.
- `setpgid` keeps a process in its session, and leaves alone a child that has run a program.
- `init` starts a session for the shell.

### Calls that start again

A call that waits returns when a signal acts. Then:

| What the signal did | `read`, `write`, `wait4` | `nanosleep`, `ppoll`, `rt_sigsuspend` |
|---------------------|--------------------------|---------------------------------------|
| no handler ran: it stopped the process, which went on | starts again | starts again, and ends when it would have |
| a handler with `SA_RESTART` | starts again | `EINTR` |
| another handler | `EINTR` | `EINTR` |

The kernel starts a call again by going back to its `ECALL`, with the first argument in `a0` as it was. `signal` in the C library sets `SA_RESTART`, as in BSD and glibc, and `siginterrupt` takes it away.

### `SA_SIGINFO`

A handler with it gets a `siginfo_t` in `a1`: the sender and its user for `kill`, the child and its status for `SIGCHLD`, the address for a fault. Tri-C has no unions yet (M26), so each field has a place of its own, and `sa_sigaction` is another name for `sa_handler`. With `SIGCHLD` ignored, or with `SA_NOCLDWAIT`, children leave no zombie: the kernel gives them to `init`, which waits for all.

### The shell

A command that stops, or runs in the background, is a **job** with a number. `jobs`, `fg` and `bg` manage them, and `kill` and `wait` accept `%N`. The shell keeps the modes of the terminal for a job that stops, and gives them back with `fg`. The first `exit` with stopped jobs only warns.

A child gives itself the terminal before it runs its program, and does not wait for the shell to do it: otherwise it could read first, and stop. For `posix_spawn` that is the action `posix_spawn_file_actions_addtcsetpgrp_np`, as in glibc 2.35.

## Alternatives considered

### Never starting a call again

It is the present rule, and simple. But each program must then put every slow call in a loop, and few do. After a stop there is no way around it: no handler ran, so a program does not expect `EINTR`.

### Linux's place for each field of `siginfo_t`

A program built for Linux does not run here in any case, since the machine is another. The layout would overlap an address and two ids, which Tri-C cannot say without unions.

### Commands of `$(…)` that can be stopped

The shell reads their output until it ends, so it would wait for a stopped command that only it can continue. They ignore `SIGTSTP`; bash and dash have the same trouble and solve it in part.

## Consequences

- A program that waits with `signal` and counts on `EINTR` must call `siginterrupt`. In this repository that is the kit's application loop only.
- kilo runs without changes.
- A job's messages change: `[1] 15` and `[1] done  sleep 1`, where the shell wrote `[15]` and `[15] done`.
- `sh` has 12% more code, so its first use of each page costs more: booting takes 6.8% more instructions than before, and a command in a loop about 8%. Once loaded, an empty line costs 2% more. Other programs stay within 2%.
- Pseudo-terminals can build on this: a terminal needs a session, a foreground group and the line discipline, and only the last still belongs to the console alone.
