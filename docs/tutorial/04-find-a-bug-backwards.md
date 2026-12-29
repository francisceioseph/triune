# Tutorial 4: Find a bug backwards

**Status:** Draft

This chapter puts a bug into the kernel, sees what it breaks, and follows a wrong value back to the instruction that wrote it. It takes about half an hour. You need this repository and an editor on the host.

## 1. One line too many

Each process has a structure in the kernel, `struct proc` in [kernel.h](../../os/kernel/kernel.h). Two of its members are neighbors:

```c
    char name[16];
    word pgid, sid;               /* the process group and the session */
```

When a process starts a program, `kexec` in [exec.c](../../os/kernel/exec.c) gives it the program's name. Someone careful wants to be sure that the name ends with a 0. Add the second line:

```c
    strncpy_k(p->name, name, 16);
    p->name[16] = 0;  /* it ends */
```

The mistake is as old as C: 16 elements are numbered from 0 to 15. Build the system into a folder of its own, and start it:

```bash
cargo run --release -p tos -- run lesson
```

The prompt appears, and the system takes no command. Nothing says why. Close the machine by killing `tos` from another terminal, since the shell does not answer to `exit`.

## 2. Where is it?

`tdb` has the same machine inside it, and looks at it from outside:

```bash
cargo run --release -p tdb -- lesson
```

Time is counted in events, which are nearly always instructions. The numbers here may differ a little from yours, but yours are the same each time. Run 20 million of them, type a command, and run on:

```
(tdb) c 20000000
| Triune OS for TRIUNE, M4
| memory: 5886 free pages of 2187 trytes; disk: 6561 blocks
| Welcome to Triune OS, a Unix-like system on a balanced-ternary machine.
| Type ls /bin to see the commands.
| root has no password yet. Run su to choose one, before another program does.
| /home/me $ 
event 20000000, hart 0, kernel, for sh (process 2)
signal_waits+60 at signal.c:414
   414                     || p->halted || p->survivor != NULL);
(tdb) type echo hello\n
(tdb) c 20000000
event 40000000, hart 0, sh (process 2)
to_msgSend+3 at msgsend.s:30
    30          LO32U   t0, 0(a0)       ; t0 = receiver->isa
```

Lines with `|` are what the console showed. The machine is not idle: the shell runs, millions of instructions after the prompt. `bt` says who called whom:

```
(tdb) bt
#0   libtobjc!to_msgSend+3 at msgsend.s:30
#1   libkit!TO_imp_TUI_TOKeyboard_nextWithTimeout_+93 at TUI.to:1418
#2   sh!TO_imp_Shell_LineEditor_edit_+237 at sh.to:4756
#3   sh!TO_imp_Shell_LineEditor_readLineWithPrompt_+282 at sh.to:4680
...
```

It asks for a key again and again, and does not get one. The kernel decides who may read from a terminal in `may_use`, in [tty.c](../../os/kernel/tty.c). Stop there:

```
(tdb) b may_use
stop 1: before may_use
(tdb) c
stop 1: before may_use
event 40000411, hart 0, kernel, for sh (process 2)
may_use at tty.c:282
   282  static word may_use(struct tty *t, struct proc *p, word s) {
(tdb) l
...
   283      if (t->session == 0 || p->sid != t->session || t->foreground == 0 || p->pgid == t->foreground)
   284          return 0;
```

A process may read if its group, `pgid`, is the one in the foreground. Is it? `p` takes expressions of C:

```
(tdb) p console.foreground
2
(tdb) p harts[0].thread->proc->pgid
0
```

The terminal waits for group 2, and the shell is in group 0. No group has that number.

## 3. Who did it?

This is the usual end of the easy part. The value is wrong, and the code that made it so ran long ago. A search through the sources finds five places that set `pgid`, all of them right.

Ask the machine instead:

```
(tdb) who harts[0].thread->proc->pgid
harts[0].thread->proc->pgid: 2 becomes 0
event 1076868, hart 0, kernel, for login (process 2)
kexec+756 at exec.c:271
   271      p->name[16] = 0;  /* it ends */
```

There it is, 39 million events earlier: a line that says `name` and writes to `pgid`. The machine now stands before that instruction, and all of it is as it was then:

```
(tdb) bt
#0   kexec+756 at exec.c:271
#1   sys_execve+129 at sysproc.c:139
#2   syscall+189 at syscall.c:222
#3   usertrap+90 at trap.c:137
#4   uservec+108 at start.s:75
...
(tdb) p &procs[1].name[16]
0hCWUU <procs+1584>
(tdb) p &procs[1].pgid
0hCWUU <procs+1584>
```

Both are the same address. And who had set it right? Ask once more:

```
(tdb) who procs[1].pgid
procs[1].pgid: 0 becomes 2
event 875042, hart 0, kernel, for init (process 2)
sys_setsid+99 at signal.c:851
   851      p->pgid = p->pid;
```

Take the line out of `exec.c` again. `git diff` should show nothing.

## 4. How it goes back

No instruction can be undone: a store forgets what was there. `tdb` does something simpler. The machine has no hidden source of chance. The clock counts instructions, and keys come when `tdb` lets them. So the same beginning always gives the same run.

`tdb` keeps a few copies of the whole machine. To go back it takes the last copy before that moment, and runs forward again. `who` does this with the stretch after the last copy, and compares the value after each event. If it did not change, it takes the stretch before that one. The method is as old as debuggers with a replay, and needs a machine that repeats itself exactly, which is why TVM has a mode without real time ([ADR-0120](../adr/0120-a-debugger-that-goes-back.md)).

Try it on a system without the bug:

- `b ls!main`, then `type ls /\n` and `c`. Step through a program in TObjC with `n`, and back with `rn`.
- `watch procs[1].pid` and `c` from the beginning: when does the first shell get its number? `rc` goes to the moment before.
- `goto 6000000`, type one thing, look, `goto 6000000` again, and type another. The second run knows nothing of the first.
- `tdb --harts 3`, `info`: three harts, each in another place. `hart 1` looks at the second.
