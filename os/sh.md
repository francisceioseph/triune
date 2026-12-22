# The shell of Triune OS

**Status:** Draft. Informative: what `/bin/sh` understands, a part of the language of POSIX's shell. Decided in [ADR-0039](../docs/adr/0039-tobjc-processes-and-the-shell.md) (the shell in TObjC), [ADR-0043](../docs/adr/0043-shell-language.md) (variables and control flow), [ADR-0045](../docs/adr/0045-signals-and-process-groups.md) (Ctrl-C), [ADR-0088](../docs/adr/0088-sessions-and-job-control.md) (jobs), [ADR-0071](../docs/adr/0071-shell-scripts.md) (scripts, functions, `case`, `$(…)` and arithmetic) and [ADR-0091](../docs/adr/0091-the-shell-that-scripts-expect.md) (`${NAME:-word}`, `IFS`, `trap`, options and more built-ins). The program is [user/bin/sh.to](user/bin/sh.to).

## Reading commands

| Command | Reads commands from |
|---------|---------------------|
| `sh` | standard input |
| `sh FILE [ARG…]` | the file: a script, with `$0` the file and `$1`, `$2` … the arguments |
| `sh -c COMMANDS [NAME [ARG…]]` | the argument, with `$0` the name |
| `sh -s [ARG…]` | standard input, with `$1`, `$2` … the arguments |

[Options](#options) come before these: `sh -e FILE`, `sh -ec COMMANDS`.

A file that is not an executable runs as a script when it is given as a command, from the shell or from any program that uses `execvp`. A first line `#!/bin/sh` is a comment.

In a script, the shell runs one line of commands at a time. An error in how a command is written ends it, with status 2. Messages name the script and the line.

When standard input is a terminal:

- The shell writes the prompt, the working directory and `$ `, or the value of `PS1` with its parameters expanded, and reads a line.
- A command that is not complete at the end of the line goes on in the next, after the prompt `> `, or that of `PS2`. That happens after `|`, `&&` or `||`, inside a quote, after a backslash at the end of the line, and inside a compound command before what ends it.

From any input:

- At the end it exits with the status of the last command, or 2 if a command was left incomplete.
- `#` at the start of a word begins a comment, which runs to the end of the line.

## Editing the line

When standard input is a terminal that echoes, the shell reads each line in raw mode, key by key, and edits it itself ([ADR-0048](../docs/adr/0048-tui-library.md)). Otherwise, as with `stty -echo` or a pipe, it reads lines as the console gives them.

| Key | Does |
|-----|------|
| Left, Right (Ctrl-B, Ctrl-F) | move the cursor |
| Home, End (Ctrl-A, Ctrl-E) | go to the start or the end of the line |
| Backspace, Delete | erase before or under the cursor |
| Up, Down (Ctrl-P, Ctrl-N) | go through the history: the last 100 lines, without repeats in a row |
| Tab | complete the word before the cursor: a program of `PATH` in the first word, else a name of a file; with one match, all of it, then a space or `/`; with several, what they share, or a list of them |
| Ctrl-U | empty the line |
| Ctrl-L | clear the screen and draw the line again |
| Ctrl-C | drop the line, show `^C`, and prompt again |
| Ctrl-D | the end of input on an empty line, else delete under the cursor |
| Enter | run the line |

The shell gives the terminal its modes back before it runs the command.

## Grammar

```
list      := and-or ((";" | "&" | newline) and-or)*
and-or    := pipeline (("&&" | "||") newline* pipeline)*
pipeline  := ["!"] command ("|" newline* command)*
command   := simple | compound redirection* | NAME "(" ")" newline* compound redirection*
simple    := (NAME=word | redirection)* [word (word | redirection)*]
compound  := if | while | for | case | "{" list "}" | "(" list ")"
if        := "if" list "then" list ("elif" list "then" list)* ["else" list] "fi"
while     := ("while" | "until") list "do" list "done"
for       := "for" NAME [newline* "in" word* (";" | newline)] newline* "do" list "done"
case      := "case" word newline* "in" newline* (["("] word ("|" word)* ")" [list] ";;" newline*)* "esac"
```

- A redirection is one of these, with `n`, a descriptor from 0 to 9, or without it for standard input or output:

  | Redirection | Descriptor `n` becomes |
  |-------------|------------------------|
  | `[n]< file` | the file, to read |
  | `[n]> file`, `[n]>> file` | the file, emptied, or written at its end |
  | `[n]>\| file` | the file, emptied even with `set -C` |
  | `[n]<> file` | the file, to read and to write, not emptied |
  | `[n]<& m`, `[n]>& m` | what descriptor `m` is, or closed if `m` is `-` |
  | `[n]<< word`, `[n]<<- word` | a here-document: the lines after this one, up to a line that is the word |

  They apply from left to right. The parameters, `$(…)` and `$((…))` of a here-document are expanded unless part of its word is quoted. `<<-` drops the tabs that begin its lines.
- The `;;` after the last item of a `case` may be left out.
- `if`, `then`, `elif`, `else`, `fi`, `while`, `until`, `do`, `done`, `for`, `case`, `esac`, `in`, `{`, `}` and `!` are reserved where a command begins, and only when no part of them is quoted.
- A pipeline holds at most 8 commands.

## Running commands

| Construct | Runs | Status |
|-----------|------|--------|
| only assignments | in the shell | that of the last `$(…)` in them, or 0 |
| simple command | a built-in or a function in the shell, or the program in a child | the program's exit status, or 128 + the signal that ended it; 127 if there is no such program, 126 if it cannot run |
| `a \| b` | each command in a child, the output of one the input of the next | that of the last command |
| `! p` | `p` | 1 if `p`'s is 0, else 0 |
| `a && b`, `a \|\| b` | `b` only if `a` succeeds, or fails | that of the last pipeline run |
| `a ; b`, new line | one after the other | that of the last |
| `a &` | `a` in the background; the shell writes `[job] pid` and goes on | 0 |
| `if`, `while`, `until`, `for` | in the shell; their lists as their words say | that of the last command of a body, or 0 if none ran |
| `case` | the list of the first item with a pattern that matches the word | that of the list, or 0 if none ran |
| `{ a; b; }` | the list, in the shell | that of the list |
| `( a; b )` | the list, in a child: what it changes in the shell is lost | that of the list |

- A program is found in the directories of `PATH` ([ADR-0041](../docs/adr/0041-environment.md)).
- Redirections after a compound command apply to all of it, and end with it.
- `for NAME` without `in` goes over the arguments, as `for NAME in "$@"` does.
- At a terminal, after each line, the shell says which background jobs have ended or stopped: `[1] done  sleep 1`, or `exit 3`, `signal 15` or `stopped` in the place of `done`.
- Each job, a pipeline or a command in the background, is a process group of its own, led by its first process ([ADR-0045](../docs/adr/0045-signals-and-process-groups.md)). A job in the foreground gets the console's foreground group, so Ctrl-C, Ctrl-\\ and Ctrl-Z reach it and not the shell, which ignores them; the shell takes the console back when the job ends. A job that a signal ended is reported, except for `SIGINT` and `SIGPIPE`.

## Functions

`NAME() { …; }` defines a function: any compound command may be its body. A function runs in the shell, with its own arguments in `$1`, `$2` … and `$#`; `$0` stays that of the script. `return` leaves it. An assignment before a call lasts as long as the call.

A name is looked for among the built-ins that are marked *special* below, then the functions, then the other built-ins, then the programs.

Functions may call themselves, about 100 calls deep; past that the shell says so and ends with status 2.

## Variables

- `NAME=value` alone sets a shell variable. Before a command's words, it sets the variable in that command's environment only.
- The variables of the environment the shell starts with are shell variables, already exported.
- `export NAME`, `export NAME=value` makes a variable part of the environment of the programs the shell runs. `export` alone writes the exported variables.
- `readonly NAME`, `readonly NAME=value` keeps a variable from changing. Changing it is an error, which ends a script.
- `unset NAME` removes a variable.
- An assignment before a built-in that is not special, or before a function, ends with it: `IFS= read -r line`.
- The shell sets `IFS`, `PPID`, `PWD` and `OLDPWD`, with `cd`, and `OPTIND`; and `$LINENO` is the line of the command.

## Expanding words

Each word of a command, of a `for` and of a redirection is expanded in four steps:

1. **Home.** An unquoted `~` that begins a word, and that ends it or has a `/` after it, becomes the value of `HOME`, and `~NAME` the home of that user. In an assignment, one after a `:` does too.
2. **Parameters, commands and arithmetic.** `$NAME` and `${NAME}` give a variable's value, or nothing. `$0` is the script and `$1` … `$9`, `${10}` … are the arguments, `$#` how many there are, and `$@` and `$*` all of them. `$?` gives the status of the last command, `$$` the shell's process id, and `$!` that of the last background job; `$-` the letters of the options. A `$` that no name follows stays a `$`.
   - `$(list)` gives what the list writes to standard output, run in a child, without the new lines at its end. `` `list` `` is the old form, where a backslash quotes `$`, `` ` `` and `\`.
   - `$((expression))` gives the value of an expression of integers of 64 bits, with the operators of C, `=` and `+=` and the like among them but not `++`, `--` or the comma, and the names of variables. A name that is not set is 0. Numbers may begin with `0x` or, in base 8, with `0`. An error in it ends a script with status 2.
3. **Splitting.** What these gave outside quotes is split into fields at the octets of `IFS`: spaces, tabs and new lines, unless it is set. A run of blanks separates two fields, and so does each other octet, with the blanks around it. With an empty `IFS` nothing is split.
4. **Pathnames.** A field with `*`, `?` or `[…]` outside quotes becomes the paths that match it, in order. `*` matches any string, `?` any octet, `[abc]` and `[a-c]` one of a class, and `[!…]` one outside it; `[[:alpha:]]` and the other classes of `<ctype.h>` may be inside. A name that begins with `.` matches only a pattern that begins with `.`. A field that matches nothing stays as written.

A parameter in braces may have an operation. Its word is expanded only if it is used, and may hold quotes:

| Written | Gives |
|---------|-------|
| `${NAME-word}` | the word if `NAME` is not set |
| `${NAME=word}` | the same, and sets `NAME` to it |
| `${NAME?word}` | an error with the word as its message, which ends a script, if `NAME` is not set |
| `${NAME+word}` | the word if `NAME` is set, else nothing |
| `${NAME:-word}`, `:=`, `:?`, `:+` | the same, with an empty value taken for none |
| `${#NAME}` | the length of the value, in octets |
| `${NAME#pattern}`, `${NAME##pattern}` | the value without the shortest, or longest, start that matches |
| `${NAME%pattern}`, `${NAME%%pattern}` | the value without the shortest, or longest, end that matches |

Quoting:

- `'…'` keeps every octet as it is.
- `"$@"` gives each argument as a field of its own, and no field if there are none; `"$*"` gives one field, with the first octet of `IFS` between them.
- `"…"` expands as step 2 says, but neither splits nor matches paths; inside it a backslash quotes `"`, `\`, `` ` `` and `$`.
- A backslash outside quotes quotes the next octet; before a new line it joins two lines.

The value of an assignment and the file of a redirection are expanded without splitting or matching paths.

## Built-ins

| Built-in | Does |
|----------|------|
| `cd [DIR]` | changes the working directory, to `HOME` without an argument and to the one before with `-`, and sets `PWD` and `OLDPWD` |
| `command [-p] NAME [ARG…]` | runs the built-in or the program of that name, not a function |
| `command -v NAME…`, `command -V NAME…`, `type NAME…` | writes what would run: its path, or its name if it is no program; or says it in words |
| `eval [ARG…]` | runs the arguments, joined by spaces, as commands; special |
| `getopts LETTERS NAME [ARG…]` | sets `NAME` to the next option of the arguments of the shell, or of these, and `OPTARG` to its argument if a `:` follows its letter; `OPTIND` is the next word to look at. Status 1 when there are no more. With a `:` before the letters it says nothing of an error, and gives `:` for a missing argument |
| `local NAME[=value]…` | in a function: the variable gets its old value back when the function ends |
| `readonly [NAME[=value]…]` | see *Variables*; special |
| `trap [COMMANDS] SIGNAL…` | see *Traps*; special |
| `:` | nothing, with status 0; special |
| `. FILE` | runs the commands of the file in this shell; a name without `/` is looked for in `PATH`; special |
| `break [N]`, `continue [N]` | leaves the N innermost loops, or goes on with the next turn of the Nth; special |
| `exec [COMMAND…]` | runs the program in place of the shell; without one, makes the redirections of the command last; special |
| `exit [N]` | exits with N, or the status of the last command; special |
| `read [-r] NAME…` | reads a line of standard input and splits it as step 3 says into the variables, the last of which takes the rest; without `-r`, a backslash quotes the next octet and joins lines; status 1 at the end of the input |
| `return [N]` | leaves a function or a file that `.` runs, with N or the status of the last command; special |
| `set [-aCefnux] [-o NAME] [--] [ARG…]` | sets [options](#options), with `+` in the place of `-` it takes them back, and makes the words, if there are any or a `--`, the arguments `$1`, `$2` …; alone, writes the variables; special |
| `shift [N]` | drops the first N arguments, or one; special |
| `umask [MODE]` | sets the bits, in octal, that new files do not get, or writes them |
| `wait [JOB…]` | waits for every job that runs, or for those named, and gives the status of the last of them |
| `jobs` | lists the jobs: `+` marks the current one, and `-` the one before it |
| `kill … %N` | `kill` is a program, but the shell gives it the group of each job named so; at a terminal only |
| `fg [JOB]`, `bg [JOB]` | continue a job, the current one if none is named, in the foreground or in the background |
| `export [NAME[=value]…]` | see *Variables*; special |
| `unset NAME…`, `unset -f NAME…` | removes variables, or functions; special |

## Options

| Option | Name | With it |
|--------|------|---------|
| `-a` | `allexport` | every variable that is set is exported |
| `-C` | `noclobber` | `>` does not empty a file that is there |
| `-e` | `errexit` | a command that fails ends the shell, unless it is the condition of an `if`, a `while` or an `until`, follows `!`, or is before the last `&&` or `\|\|` |
| `-f` | `noglob` | patterns do not become names of files |
| `-n` | `noexec` | a script is read but not run |
| `-u` | `nounset` | a parameter that is not set is an error, which ends a script, except `$@` and `$*` |
| `-x` | `xtrace` | each command is written to standard error before it runs, after the value of `PS4`, or `+ ` |
| | `pipefail` | the status of a pipeline is that of its last command that failed |

`set -o` lists them, and `set +o` writes the commands that set them again.

## Traps

`trap COMMANDS SIGNAL…` runs the commands when a signal comes, named as `INT`, `SIGINT` or by its number. `EXIT` or 0 is the end of the shell. With empty commands the signal is ignored, also by the programs that the shell runs. `trap - SIGNAL…` brings back what happens by default, and `trap` alone lists the traps.

- The commands run after the command that the shell waits for, or between two of a list. `$?` is as before after them. `wait` ends at once, with 128 + the signal.
- `( … )`, `$(…)` and jobs in the background begin without the traps, and with what is ignored still ignored.
- The commands for `EXIT` run once, also when they call `exit`, which then gives the status.

## Not supported

The options `-v`, `-m`, `-b` and `-h`, options after `#!/bin/sh`, `++`, `--` and the comma in `$((…))`, aliases, `fc`, `hash`, `times`, `ulimit`, `CDPATH` and `ENV`.

## Differences from POSIX

- An error in a special built-in or its redirections gives status 2, and the script goes on; in POSIX it ends.
- A variable in `$((…))` must hold a number, not an expression.
- An assignment before a function is not exported during the call.
- A command in the background without job control does not ignore `SIGINT` and `SIGQUIT`, and shares standard input.
- A pipeline holds at most 8 commands.
