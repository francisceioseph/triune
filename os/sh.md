# The shell of Triune OS

**Status:** Draft. Informative: what `/bin/sh` understands, a part of the language of POSIX's shell. Decided in [ADR-0039](../docs/adr/0039-tobjc-processes-and-the-shell.md) (the shell in TObjC), [ADR-0043](../docs/adr/0043-shell-language.md) (variables and control flow) and [ADR-0045](../docs/adr/0045-signals-and-process-groups.md) (jobs and Ctrl-C). The program is [user/bin/sh.to](user/bin/sh.to).

## Reading commands

- The shell writes the prompt, the working directory and `$ `, and reads a line.
- A command that is not complete at the end of the line goes on in the next, after the prompt `> `. That happens after `|`, `&&` or `||`, inside a quote, after a backslash at the end of the line, and inside `if`, `while` or `for` before its `fi` or `done`.
- At the end of input it exits with the status of the last command, or 2 if a command was left incomplete.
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
command   := simple | if | while | for
simple    := (NAME=word | redirection)* [word (word | redirection)*]
if        := "if" list "then" list ("elif" list "then" list)* ["else" list] "fi"
while     := "while" list "do" list "done"
for       := "for" NAME [newline* "in" word* (";" | newline)] newline* "do" list "done"
```

- A redirection is `< file`, `> file` or `>> file`.
- `if`, `then`, `elif`, `else`, `fi`, `while`, `do`, `done`, `for`, `in` and `!` are reserved where a command begins, and only when no part of them is quoted.
- A pipeline holds at most 8 commands.

## Running commands

| Construct | Runs | Status |
|-----------|------|--------|
| simple command | a built-in in the shell, or the program in a child | the program's exit status, or 128 + the signal that ended it |
| `a \| b` | each command in a child, the output of one the input of the next | that of the last command |
| `! p` | `p` | 1 if `p`'s is 0, else 0 |
| `a && b`, `a \|\| b` | `b` only if `a` succeeds, or fails | that of the last pipeline run |
| `a ; b`, new line | one after the other | that of the last |
| `a &` | `a` in the background; the shell writes `[pid]` and goes on | 0 |
| `if`, `while`, `for` | in the shell; their lists as their words say | that of the last command of a body, or 0 if none ran |

- A program is found in the directories of `PATH` ([ADR-0041](../docs/adr/0041-environment.md)).
- After each line, the shell writes `[pid] done` for each background job that has ended.
- Each job, a pipeline or a command in the background, is a process group of its own, led by its first process ([ADR-0045](../docs/adr/0045-signals-and-process-groups.md)). A job in the foreground gets the console's foreground group, so Ctrl-C and Ctrl-\\ reach it and not the shell, which ignores them; the shell takes the console back when the job ends. A job that a signal ended is reported, except for `SIGINT` and `SIGPIPE`.

## Variables

- `NAME=value` alone sets a shell variable. Before a command's words, it sets the variable in that command's environment only.
- The variables of the environment the shell starts with are shell variables, already exported.
- `export NAME`, `export NAME=value` makes a variable part of the environment of the programs the shell runs. `export` alone writes the exported variables.
- `unset NAME` removes a variable.

## Expanding words

Each word of a command, of a `for` and of a redirection is expanded in three steps:

1. **Parameters.** `$NAME` and `${NAME}` give a variable's value, or nothing. `$?` gives the status of the last command, `$$` the shell's process id, and `$!` that of the last background job. A `$` that no name follows stays a `$`.
2. **Splitting.** What a parameter gave outside quotes is split into fields at spaces, tabs and new lines.
3. **Pathnames.** A field with `*`, `?` or `[…]` outside quotes becomes the paths that match it, in order. `*` matches any string, `?` any octet, `[abc]` and `[a-c]` one of a class, and `[!…]` one outside it. A name that begins with `.` matches only a pattern that begins with `.`. A field that matches nothing stays as written.

Quoting:

- `'…'` keeps every octet as it is.
- `"…"` expands parameters, but neither splits nor matches paths; inside it a backslash quotes `"`, `\` and `$`.
- A backslash outside quotes quotes the next octet; before a new line it joins two lines.

The value of an assignment and the file of a redirection are expanded without splitting or matching paths.

## Built-ins

| Built-in | Does |
|----------|------|
| `cd [DIR]` | changes the working directory, to `HOME` without an argument, and sets `PWD` |
| `exit [N]` | exits with N, or the status of the last command |
| `wait` | waits for every background job |
| `export [NAME[=value]…]` | see *Variables* |
| `unset NAME…` | see *Variables* |

## Not supported

Functions, `case`, `until`, `break` and `continue`, command substitution `$(…)` and `` `…` ``, arithmetic `$((…))`, here-documents, `2>` and other descriptors in redirections, the positional parameters `$1` …, and reading commands from a file.
