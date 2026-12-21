# ADR-0067: Let Log Out end the session that `tos run --display` starts

- **Status:** Accepted; what it says of `paint`, which is now a window, is superseded by [ADR-0075](0075-pictures-in-windows.md)
- **Date:** 2026-12-19
- **Affects:** `tos run`, `paint`

## Context

With [ADR-0062](0062-the-workspace.md), `tos run --display` types `workspace`, and Log Out goes back to the shell. But the shell talks to the terminal that `tos` was started from, not to the window. The window goes black, takes no key that shows, and looks broken. The user met this on the first day, and also found `paint`, opened from the Dock, hard to leave: only the key `q` did, and nothing said so.

## Decision

- `tos run --display` types `workspace && exit`. Log Out ends the Workspace, so the shell ends, the machine stops and the window closes.
- If the Workspace fails, `exit` does not run. The shell stays, and the terminal shows why.
- With `--shell`, or in a terminal, `workspace` is a command as any other, and Log Out goes back to the shell.
- What the Dock opens must show how to leave it. `paint` says `Q: back` in its bar, beside an x that a click presses. It becomes a window in a later milestone.

This supersedes only what ADR-0062 says of Log Out in its section 7.

## Alternatives considered

### A screen to log in

It would show the logo and a way back in. With one user and no password it would only be one more click, and one more program.

### A notice on the screen

It would say that the shell is in the terminal. The window would still be of no use.

## Consequences

**Easier:**

- Log Out does what people expect of it, and nothing is left running.

**Harder:**

- Going from the Workspace to the shell and back needs `--shell`.
