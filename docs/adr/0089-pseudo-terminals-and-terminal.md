# ADR-0089: Pseudo-terminals, and Terminal

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** [os/interface.md](../../os/interface.md) §2, §3, §4 and §6, the kernel, the C library, the `TUI` kit, the font, `workspace`

## Context

The console was the only terminal, and its line discipline a part of its driver. A shell in a window needs a terminal that a program plays instead of a machine. That is a **pseudo-terminal**: what one side writes, the other reads as typed. Ports expect them too: `script`, `tmux` and every test of a terminal program use one.

A desktop must also hear from the shell while it waits for keys and the mouse, and show letters that are all as wide.

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

### The kernel

- **One line discipline**, in `tty.c`, serves the console and the pseudo-terminals. The driver of the console keeps the hardware.
- **Eight pseudo-terminals**, each in one page of memory, which exists only while a side is open. Opening `/dev/ptmx` makes one and gives its **master**; the ninth is `ENOSPC`. The **slave** is `/dev/pts/N`, where `TIOCGPTN` tells `N`.
- **The slaves are eight files of the disk.** Only root and the user who opened the master may open a slave, whatever the mode of the file says. So `grantpt` and `unlockpt` have nothing left to do, and there is no lock.
- **Output is processed for pseudo-terminals only**: `OPOST` with `ONLCR` writes a carriage return before a new line. The console leaves it to the host's terminal, as [ADR-0047](0047-termios.md) says.
- **The ends:** once every slave has closed, the master reads what is left and then gets `EIO`, and `ppoll` says `POLLHUP`. Once the master closes, the leader of the session gets `SIGHUP`, the foreground group `SIGHUP` and `SIGCONT`, a slave reads 0, and writing to it is `EIO`.
- **The controlling terminal** is the first terminal that the leader of a session without one opens, as in Linux, unless it says `O_NOCTTY`. `/dev/tty` is that terminal, or `ENXIO`.
- **`O_CLOEXEC`** works in `openat`, `dup3` and `pipe2`. A desktop needs it: a shell that held the master of its own terminal would never see it close.

### The C library

`posix_openpt`, `grantpt`, `unlockpt`, `ptsname`, `ttyname`, and `openpty`, `forkpty` and `login_tty` of BSD, in `<pty.h>`; and `posix_spawn_file_actions_addchdir`, of POSIX.1-2024.

### The kit

- **Sources.** `watch(_:action:)` of `TOApplication` runs an action whenever a descriptor can be read. The keyboard waits for the keys, the mouse and these at once, and keys come first: a program that writes without end does not lock the user out.
- **Cells.** `drawCells` of a context draws letters that are all as wide, each run with its style. The font has two more faces, Noto Sans Mono, regular and bold, at 13 pixels: every letter fits in 8 × 16 pixels, so 80 × 24 cells take 640 × 384.

### Terminal

`TOTerminalWindow`, of the module `Terminal`, starts `/bin/sh` in the user's folder on a pseudo-terminal, as the leader of a session. `TOCells` is the terminal itself, and draws nothing: a program can test it alone.

- It follows the sequences of a VT100, and those of xterm that programs here and common ones use: colors, the other screen, scrolling in part, letters and lines in and out, the title, and clicks of the mouse.
- It answers what a program asks, as a VT102.
- 200 lines that left the top are kept, and the wheel goes back to them.
- Alt C copies what the mouse selected and Alt V types it, from and to every window of the Workspace. Other keys go to the program.
- A window closes when its shell ends. It asks first if something else runs in it.

A letter outside ASCII shows as `?`, one for each, until M26 brings a font that has more.

## Alternatives considered

### A file system for `/dev/pts`

Linux makes each slave a file as its master opens, with the owner that it should have. It needs a second kind of file system and mounting, for eight names. The check of the owner in `open` gives the same protection.

### Processing output for the console too

One rule for both would be simpler to say. The host's terminal already does it, so each line would get two carriage returns, and every transcript in this repository would change.

### A process for each window of a terminal

It is how it should be, and what M27 is for. Today the Workspace is one process that draws all of its windows ([ADR-0062](0062-the-workspace.md)).

### The terminal of the kit's own font

The letters of Noto Sans have different widths, so columns would not line up.

## Consequences

- The desktop no longer needs the host's terminal for a shell.
- The shell must write a new line after a line that was edited once the modes of the terminal are back, since a raw terminal takes it for a move down.
- A window of a terminal has a fixed size, because no window of the kit changes its size yet.
- While a program writes without end, the Workspace draws once for each 1024 octets.
- `ppoll` still looks at 16 descriptors at most, so one application watches at most 14 besides the keys and the mouse.
