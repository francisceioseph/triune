# ADR-0045: Deliver signals to handlers on the user's stack, group processes, and let Ctrl-C signal the foreground group

- **Status:** Accepted; that a fault always ends the process is superseded by [ADR-0079](0079-faults-are-signals.md); that calls never start again and that the signals that stop do nothing, by [ADR-0088](0088-sessions-and-job-control.md)
- **Date:** 2026-12-12
- **Affects:** [os/interface.md](../../os/interface.md) §2, §3 and §5, the kernel, the C library, `System`, `init`, `sh`, `kill`

## Context

Milestone M10 moves Triune OS toward POSIX ([ADR-0003](0003-posix-and-binary-interop.md)). Until now any signal ended its target:

- `kill` set a field that the process read on its way back to mode U;
- a program could not catch, block or ignore a signal;
- nothing let a process wait for one;
- the console had no way to interrupt the program in front of it.

The shell of [ADR-0043](0043-shell-language.md) runs loops, so a user needs Ctrl-C to stop one without losing the shell.

## Decision

### 1. Signals

- **Numbers.** Signals 1 … 31 exist, with Linux's numbers.
- **State per process.** Each process has:
  - a set of pending signals and a set of blocked ones, each a word whose binary digit *s* − 1 stands for signal *s*;
  - for each signal, a handler, flags, a restorer and a mask.
- **Sending.** Sending a signal makes it pending, unless the target ignores it. If the target sleeps, it wakes.
- **Delivery.** On every return to mode U, the kernel takes the lowest pending signal that is not blocked:
  - **default action:** it ends the process, with the signal as its wait status. The exceptions do nothing: `SIGCHLD`, `SIGURG` and `SIGWINCH`, and the stop and continue signals, since there is no job control.
  - **handler:** the kernel writes a frame on the user's stack, holding the interrupted registers and the blocked set. It then starts the handler with the signal in `a0`, `ra` at the restorer and `sp` below the frame. While the handler runs, the action's mask is blocked, and so is the signal itself unless `SA_NODEFER`. `SA_RESETHAND` restores the default.
- **Returning.** `rt_sigreturn` reads the frame back and checks its magic word; a frame that fails the check ends the process with `SIGSEGV`.
- **The restorer.** Linux's `SA_RESTORER` is required for a handler: the C library passes `__restore_rt`, three instructions that call `rt_sigreturn`. This puts no code of the kernel in user memory.
- **Interrupted calls.** A pending signal that will act ends a waiting `read` of the console or a pipe, a `write` to a pipe, `wait4`, `nanosleep` and `rt_sigsuspend` with `EINTR`. Calls are never restarted (`SA_RESTART` is not offered).
- **Other cases:**
  - `SIGKILL` and `SIGSTOP` cannot be caught or blocked.
  - A fault still ends the process with `SIGSEGV`, even if it has a handler, because returning to the faulting instruction would fault again.
  - Writing to a pipe without readers sends `SIGPIPE` as well as returning `EPIPE`.
  - `fork` keeps the handlers, the blocked set and the group, and starts with nothing pending and no alarm.
  - `execve` sets handled signals back to the default and keeps ignored ones ignored, as POSIX says.

### 2. Calls

| `a5` | Call | Restrictions |
|-----:|------|--------------|
| 133 | `rt_sigsuspend` | |
| 134 | `rt_sigaction` | `struct sigaction` of 32 octets: handler, flags, restorer, mask |
| 135 | `rt_sigprocmask` | |
| 139 | `rt_sigreturn` | |
| 103 | `setitimer` | `ITIMER_REAL` only, without an interval: what `alarm` needs. The alarm fires at the first timer tick after it is due |
| 154, 155 | `setpgid`, `getpgid` | a process may move only itself or a child, into a group that exists or a new one of its own id |
| 29 | `ioctl` | on the console only: `TIOCGPGRP` and `TIOCSPGRP`, the foreground group; `ENOTTY` otherwise |

`kill` gains Linux's targets: 0 for the caller's group, −1 for every process but init, and −*g* for group *g*. Signal 0 only checks that the target exists.

### 3. The console and the shell

- **The console.**
  - It has a foreground group, none at first.
  - Ctrl-C (3) drops the line being typed, echoes `^C` and a new line, and sends `SIGINT` to the foreground group. Ctrl-\\ (28) does the same with `SIGQUIT`.
- **`init`.** It is in group 1 and ignores both signals.
- **The shell.**
  - It puts itself in a group of its own, takes the console's foreground, and ignores `SIGINT` and `SIGQUIT`.
  - Each job is a group led by its first process: a simple command that runs a program, a pipeline, or a list in the background. A foreground job gets the console while it runs.
  - Its children take both signals back before they run their programs.
  - It reports a job that a signal ended, except for `SIGINT`, whose `^C` the console already shows, and `SIGPIPE`, which ends a writer whose reader has gone, as in `yes | head`.
- **The C library** gains:
  - `<signal.h>`: `sigaction`, `signal`, `raise`, `killpg`, `sigprocmask`, `sigsuspend` and the set functions;
  - in `<unistd.h>`: `alarm`, `pause`, `setpgid`, `getpgid`, `getpgrp`, `tcgetpgrp` and `tcsetpgrp`.
- **`System`** gains `TOProcess.group()`, `setGroup(of:to:)`, `setForeground(_:)` and `setInterruptible(_:)`.
- **Utilities.**
  - `kill` takes `-NAME`, `-s NAME`, `--` before negative ids, and `-l`.
  - A new utility, `yes`, writes a line again and again.

## Alternatives considered

### A trampoline mapped by the kernel

Some kernels map a page of their own code, the *signal trampoline*, into every process. Triune OS would need a new kind of mapping for it, while `SA_RESTORER` asks only for three instructions in the C library, as Linux on most architectures does.

### Restarting calls

`SA_RESTART` makes an interrupted `read` start again after the handler. It needs the kernel to rewind the call: to keep `epc` and the arguments. Without it, programs see `EINTR` and retry, which `System`'s callers do not yet need.

### Job control

Stopping and continuing jobs with Ctrl-Z, `fg` and `bg` needs stopped processes, `SIGTTIN` and `SIGTTOU`, and `waitpid` with `WUNTRACED`. Process groups and the foreground group, which this ADR adds, are its basis, so it can come later.

## Consequences

- A loop or a long program can be stopped with Ctrl-C, and the shell goes on.
- Programs can clean up on `SIGTERM`, sleep until a signal with `pause`, and time out with `alarm`.
- The boot tests need console input that arrives while a program runs. The test feeds it in parts, each released after a number of instructions.
- A signal pending for a process that never leaves mode U waits for the next timer interrupt, at most 20 000 ticks.
- Each process grows by 4 × 32 words of actions. The table of 32 processes stays small.
