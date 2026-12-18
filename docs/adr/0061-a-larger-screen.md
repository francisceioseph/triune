# ADR-0061: Make TVM's screen 1024 × 768 pixels

- **Status:** Accepted
- **Date:** 2026-12-18
- **Affects:** spec chapter 9, TVM

## Context

[ADR-0055](0055-screen-pointer-blitter.md) gave TVM a screen of 640 × 480 pixels. Milestone M17 adds a menu at its left and a Dock at its right. Between them about 470 columns would be left, and the window of `files` alone takes 528.

Programs do not depend on the size. `WIDTH` and `HEIGHT` are registers, the kernel gives them with `SCREEN_SIZE`, and the kit lays itself out from them.

## Decision

On TVM the screen has **1024 × 768** pixels. Spec §9.8 changes in the one line that gives the two values. The registers, the format of a pixel, the blitter and the pointer stay as they are. This supersedes only the size in ADR-0055; its other decisions stand.

## Alternatives considered

### Keep 640 × 480

No change to the spec, but the menu and the Dock would leave room for one window at a time.

### 800 × 600

It costs less than 1024 × 768, but leaves about 630 columns between the menu and the Dock: one window of `files` and little more.

### A size chosen when TVM starts

The registers allow it. Pictures in tests and measures would then depend on an option, and no program needs it yet. A later decision may add it.

## Consequences

- Windows fit side by side, and a browser of folders has room for columns.
- The framebuffer takes 786 432 trytes, 5.5% of the default RAM, instead of 307 200.
- A picture costs the host more, measured on a Ryzen 7 5825U as the median of 200. All three are under the 16 ms between pictures:

| Of one picture | 640 × 480 | 1024 × 768 |
|----------------|----------:|-----------:|
| copy it from RAM | 0.03 ms | 0.06 ms |
| compare it with the last | 0.12 ms | 0.30 ms |
| turn its pixels into colors | 0.28 ms | 0.73 ms |

- What a program draws costs the same, since only what changes is painted. The workload `draw` of the speed benchmark takes 7.37 million instructions and 0.073 s with either size.
- The window of `tos run --display` takes more of the host's screen, and does not fit one of 1024 × 768 or less.
- `paint` places its palette from the bottom of the screen, where it had fixed rows.
