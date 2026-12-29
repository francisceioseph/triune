# ADR-0125: Users who share a machine

- **Status:** Accepted
- **Date:** 2026-12-28
- **Affects:** `os/kernel/`, the C library, `login`, `su`, `passwd`, `id`, `useradd` and its kind, `welcome`, `Users.app`, `/etc/shadow`, [os/interface.md](../../os/interface.md)

## Context

The system disk has the users `root` and `me`, and neither has a password ([ADR-0093](0093-init-sessions-and-passwords.md)). Whoever sits at the machine becomes `root` with one word, and so does every program that `me` runs. A process is in one group only ([ADR-0086](0086-owners-and-modes.md)). To make a user, one edits three files.

[Milestone M33](../architecture/roadmap.md#m33-users) wants two users who share a machine, neither of whom reads the files of the other or becomes `root` without its password. The project owner decided before that the session still begins without a question. What was open is how `root` gets its password.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

### The first password of root

**Whoever asks first chooses it.** On the system disk `/etc/shadow` has `!` as the password of `root`: none was chosen yet. The first `su` says so and has `passwd` ask for a new one, twice. From then on `su` asks for it. `login` never lets anybody in with `!`.

Until then `login` says so in the terminal at the start of each session. A session that begins in a window does not. The project owner chose this in the review, and not a question at the first start.

`!` means this for user 0 only. For others it is as `*`: no password fits. A password that is empty still means that nobody asks, and `passwd -d root` gives that back to who wants it.

`passwd` changes the file only if the old password in it is still the one that it saw. Else one could begin to choose the first password, wait until someone else has done so, and take the machine.

### The session

`me` still comes in without a question, as `/etc/autologin` says. Without that file `login` asks. The homes have mode 0700.

**The console changes hands.** `login` makes the user of the session the owner of `/dev/console`, `/dev/screen` and `/dev/pointer`, with mode 0600. Before it asks for a name it calls `vhangup`, call 58 as in Linux: what processes of other users than `root` have open of these three devices gives `EIO` from then on. So a program that someone left behind neither reads the password of the next one nor draws a false window. The shell of a session opens the console again as its user, so that this holds for what it hands on too.

### Groups

A process has up to 27 more groups. `getgroups` (158) and `setgroups` (159) have the numbers of Linux, and only the effective user 0 may set them. They count wherever the effective group of a process counted: for the bits of the group, for `chown` to a group and for the set-group-ID bit. `fork` and `execve` keep them. `login` and `su` take them from the last field of `/etc/group`, with `initgroups`. `id` shows them, and has `-G`.

### Making and changing users

`useradd`, `usermod`, `userdel`, `groupadd` and `groupdel` have the names and the common options of Linux, and only `root` may run them. They are in TObjC, since they run as `root` for `root`; all are thin over the module `Accounts`.

- **A new user** gets the next number from 1000 on, a group of its own with the same name, and a home with mode 0700. Its password is `!`, so nobody comes in before `passwd NAME`.
- **A user is removed** only when no process is left of it. Its files stay, but for the home with `userdel -r`.
- **The three files change together.** Each command first makes `/etc/passwd.new`, `/etc/shadow.new` and `/etc/group.new`, which no two can do at once, and `passwd` makes the second one too. Then it reads, writes the new files whole, and renames them, `/etc/passwd` last: a machine that stops in the middle has no user without a password entry that says so.
- A line that a command does not understand stays as it is.

### The window Users

`/apps/Users.app` shows users and groups to everybody. To change something it starts `su`, answers what that asks with a password typed in the window, and keeps the shell of `root` that it gets until its user locks it again. It runs the five commands and `passwd`, so there is one place that writes the files, and no program with a window runs as `root`. A user changes their own password without `root`.

A field for a password shows a star for each character, and a reader of the screen hears only that it is hidden.

### The login screen

`login -w` asks in a window. `login` itself draws nothing: it starts the program `welcome` as the user `welcome`, who owns nothing and may do nothing else, and talks with it over two pipes. `welcome` sends a name and a password; `login` checks them, and answers `no` or takes the screen back. The session is then the workspace. A button stops the machine. `welcome` is in a session of its own, so that nothing of it can reach the terminal of the session that follows.

If there is no screen, `login` asks in the terminal. The system disk does not use `-w`; one line of `/etc/inittab` does. Such a machine runs in a window with `tos run --display --shell`, because without `--shell` the host types the command that opens the workspace.

## Alternatives considered

### Ask for a password of root at the first start

It is what installers do. But there is no installer here: the disk is made by a program, thousands of times in tests, and the first thing a new reader meets would be a question about something not needed yet.

### Lock root, and give `me` a `sudo`

Then the password of `me` is that of the machine, and `me` has none. `sudo` is also a large program that runs as `root` for others, with a language of its own for its rules.

### A password that everybody knows, such as `root`

It protects nothing, and people do not change it.

### A window that runs as root

The kit, the fonts and the link to the window server are more than 10 000 lines, and all of them would have the rights of `root`.

### Edit the files with an editor

It works, and will. But one slip in `/etc/passwd` locks everybody out, and the home, its owner and three files belong together.

### End all processes of a user with the session

It also makes the console free. But it ends a server or a long computation that was meant to go on, which Unix has always allowed.

## Consequences

- Positive: a program that `me` runs cannot become `root` any more, once the password is chosen. Until then it can, and could choose the password: the first `su` is worth doing early.
- Positive: groups let users share a folder, and nobody else.
- Negative: the window server lets any program of the same user draw what looks like the question for a password. An unlocked Users window is also open to other programs of that user, as any shell of `root` in a terminal is.
- Negative: `su user` in a session does not give that user the screen.
- Negative: the disk is still a file of the host, which reads all of it.
