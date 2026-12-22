# Triune OS and POSIX

**Status:** Draft. Informative: where Triune OS and its C library stand against POSIX.1-2017. The interface itself is defined in [interface.md](interface.md).

Triune OS aims at POSIX compatibility so that C software can be ported to it ([ADR-0003](../docs/adr/0003-posix-and-binary-interop.md)). The first version, of milestone M4, covers what a shell and the core utilities need. This page lists, for each area, what exists, what differs, and what is missing.

## The foundations

| Requirement | State |
|-------------|-------|
| `CHAR_BIT` = 8 | Met: `char` holds an octet in a tryte ([spec §11.1](../spec/11-c-abi.md#111-data-types)) |
| Integer types of at least 32 bits, `long` of 64 | Met: the LP64 model |
| Files and pipes as streams of octets | Met: a tryte outside 0 … 255 cannot be written ([interface.md §2](interface.md#2-system-calls)) |
| Error values in `errno` | Met, with Linux's values |

## System interfaces

| Area | Implemented | Differs | Missing |
|------|-------------|---------|---------|
| Processes | `fork`, `execve`, `execv`, `execvp` (through `PATH`, and through `sh` for scripts), `_exit`, the environment (`environ`), `wait`, `waitpid`, `getpid`, `getppid`, process groups and sessions (`setpgid`, `getpgid`, `getpgrp`, `killpg`, `setsid`, `getsid`), `WUNTRACED` and `WCONTINUED`, `posix_spawn` and `posix_spawnp` with their file actions (`addchdir` too) and attributes | `posix_spawn` has no scheduling attributes | `vfork`, `waitid`, `nice` |
| Signals | `kill`, `raise`, `sigaction`, `signal`, `sigprocmask`, `sigaltstack`, `sigsuspend`, `sigpending`, `siginterrupt`, `pause`, `alarm`, `SA_RESTART`, `SA_SIGINFO`, stopping and continuing, the `sigset_t` functions, `SIGPIPE`, `EINTR` | Signals 1 … 31; `sa_sigaction` is `sa_handler` by another name; `si_code` says 1 for every fault; a stack that overflows can be caught with `sigaltstack` | `sigqueue`, `sigwait`, real-time signals, `setitimer` intervals |
| Files | `open`, `creat`, `close`, `read`, `write`, `lseek`, `dup`, `dup2`, `dup3`, `pipe`, `pipe2`, `fcntl`, `O_CLOEXEC`, `O_NONBLOCK`, `poll`, `ppoll`, `select`, `pselect`, `fstat`, `stat`, `lstat`, `rename`, `link`, `symlink`, `readlink`, `access`, `chmod`, `fchmod`, `chown`, `lchown`, `fchown`, `umask`, `ftruncate`, `truncate`, `remove`, the `…at` functions, `fsync`, `fdatasync`, `sync` | `fcntl` has no record locks | `mkfifo`, `lockf` |
| Directories | `mkdir`, `rmdir`, `unlink`, `chdir`, `getcwd`, `fchdir`, `opendir`, `fdopendir`, `readdir`, `rewinddir`, `dirfd`, `closedir` | | `seekdir`, `telldir`, `scandir`, `nftw` |
| Memory | `mmap`, `munmap`, `mprotect`, `msync`, `getpagesize`, `brk`, `sbrk`, `malloc`, `calloc`, `realloc`, `free` | Memory is promised before it is given: `fork` and `brk` give `ENOMEM`, and no program ends later for lack of memory. `free` never merges blocks; small blocks are kept in lists by size. A page has 2187 trytes, and cannot be written and executed at once | `mlock`, `shm_open`, `posix_madvise` |
| Users | owners, groups and modes, with the set-ID and sticky bits; `getuid`, `geteuid`, `getgid`, `getegid`, `setuid`, `setgid`, `setreuid`, `setregid`; `/etc/passwd` and `/etc/group` | No passwords | supplementary groups, `seteuid`, `setegid`, access control lists |
| Time | `time`, `clock_gettime`, `nanosleep`, `sleep`, `gmtime`, `timegm`, `strftime`, `utimensat`, `futimens`, `st_atime`, `st_mtime`, `st_ctime` | Every time is UTC and files keep whole seconds; `st_atime` changes at the first read after a change, or once a day; sleeps end at the timer's ticks, every 20 000 ticks (20 ms) | `localtime`, time zones, `times`, `clock`, `setitimer` |
| Terminals | a line discipline on `/dev/console` with `termios`: `tcgetattr`, `tcsetattr`, `tcflush`, `cfmakeraw`, canonical and noncanonical input, `ECHO`, `ISIG`, `ICRNL`, `VMIN` and `VTIME`; `isatty`; `ioctl`; Ctrl-C, Ctrl-\\ and Ctrl-Z signal the foreground group; job control with `SIGTTIN`, `SIGTTOU` and `TOSTOP`; `tcgetpgrp`, `tcsetpgrp`, `tcgetsid`; the window size with `TIOCGWINSZ` and `TIOCSWINSZ`, and `SIGWINCH`; pseudo-terminals: `posix_openpt`, `grantpt`, `unlockpt`, `ptsname`, `openpty`, `forkpty`, `login_tty`; `ttyname`; `/dev/tty`; `O_NOCTTY` | On the console `OPOST` and `ONLCR` are kept but change nothing, since the host's terminal does it; `ioctl` takes one pointer argument | `tcdrain`, `tcsendbreak`, `tcflow`, speeds other than 38400, `VEOL`, `VSTART`, `VSTOP`, `ttyname_r`, `ctermid` |
| System | `uname`, `sysinfo` (of Linux), `getrusage`, `sysconf`, `pathconf`, `fpathconf` | `getrusage` counts page faults only | `confstr` |
| Threads | | | `pthread_*` |

## The C library

| Header | Implemented |
|--------|-------------|
| `<stdio.h>` | `fopen`, `fdopen`, `fclose`, `fflush`, `fgetc`, `getc`, `getchar`, `fgets`, `getline`, `fputc`, `putc`, `putchar`, `fputs`, `puts`, `fread`, `fwrite`, `feof`, `ferror`, `fileno`, `printf`, `fprintf`, `sprintf`, `snprintf`, `vfprintf`, `vsnprintf`, `sscanf`, `vsscanf`, `perror`. `printf` knows the flags `-` and `0`, a width and a precision, each a number or `*`, `l`, and `d i u x X o c s p %`; no floating point |
| `<stdlib.h>` | `malloc`, `calloc`, `realloc`, `free`, `exit`, `atexit`, `abort`, `atoi`, `atol`, `strtol`, `strtoul`, `getenv`, `setenv`, `unsetenv`, `putenv`; `environ` is in `<unistd.h>` |
| `<string.h>` | `strlen`, `strcmp`, `strncmp`, `strcpy`, `strncpy`, `strcat`, `strchr`, `strrchr`, `strstr`, `strdup`, `strerror`, `memcpy`, `memmove`, `memset`, `memcmp` |
| `<setjmp.h>` | `setjmp`, `longjmp` |
| `<getopt.h>` | `getopt` with `optarg`, `optind`, `opterr`, `optopt`; also in `<unistd.h>` |
| `<ctype.h>` | the ASCII classes and `toupper`, `tolower` |
| `<time.h>` | `time`, `clock_gettime`, `nanosleep`, `gmtime`, `gmtime_r`, `timegm`, `strftime` (`%a %b %d %e %H %M %S %Y %y %m %j %s %F %T %D %Z %n %t %%`) |
| `<sys/time.h>` | `gettimeofday`, which takes no time zone |
| `<signal.h>` | `kill`, `killpg`, `raise`, `sigaction`, `signal`, `siginterrupt`, `sigprocmask`, `sigpending`, `sigaltstack`, `sigsuspend`, `sigemptyset`, `sigfillset`, `sigaddset`, `sigdelset`, `sigismember`, `sig2str`, `str2sig` |
| `<fnmatch.h>` | `fnmatch` with `FNM_PATHNAME`, `FNM_PERIOD` and `FNM_NOESCAPE` |
| `<poll.h>`, `<sys/select.h>`, `<pty.h>`, `<termios.h>`, `<spawn.h>`, `<sys/mman.h>` | the system interfaces above |
| `<pwd.h>`, `<grp.h>` | `getpwnam`, `getpwuid`, `getpwent`, `getgrnam`, `getgrgid`, `getgrent` |
| `<limits.h>` | the limits of the integer types, `NAME_MAX`, `PATH_MAX`, `SYMLOOP_MAX`, `ARG_MAX`, `PIPE_BUF` and what `sysconf` gives |
| `<unistd.h>`, `<fcntl.h>`, `<sys/stat.h>`, `<sys/wait.h>`, `<dirent.h>`, `<signal.h>`, `<sys/utsname.h>` | the system interfaces above |

## Utilities

| Utility | Options |
|---------|---------|
| `sh` | commands, `\|`, `<`, `>`, `>>`, `&`, `;`, `&&`, `\|\|`, `!`, quotes, variables, `$?`, `$$`, `$!`, splitting, globbing, `if`, `while`, `for`, `until`, `case`, `{ }`, `( )`, functions, scripts in files, `$1` … `$@`, `$(…)`, `$((…))`, `<<`, `2>&1`, `cd`, `exec`, `exit`, `wait`, `export`, `unset`, `break`, `continue`, `read`, `return`, `set --`, `shift`, `umask`, `.`, `:`, `jobs`, `fg`, `bg`, `${NAME:-word}` and its relatives, `~`, `IFS`, `trap`, `set -e` and other options, `eval`, `getopts`, `readonly`, `command`, `type` ([sh.md](sh.md)); no aliases, `fc`, `times` or `ulimit` |
| `cat`, `chmod` (`-R`; octal and `u+x` forms), `chown` (`-R`, `USER:GROUP`), `cp` (`-r`; keeps modes), `date` (`-r SECONDS`, `+FORMAT`), `echo` (`-n`), `env` (`-i`, `NAME=value`, a command), `grep` (`-v`, `-c`; a fixed string), `head` (`-n`), `id` (`-u`, `-g`, `-n`), `kill` (`-N`, `-NAME`, `-s NAME`, `-l`, groups), `ln` (`-s`), `ls` (`-a`, `-l`, with the mode, the owner, the group and the day of the last change), `mkdir`, `mv`, `printf` (no floating point), `pwd`, `readlink`, `rm` (`-d`, `-r`), `sleep`, `sort` (`-r`, `-n`), `su` (`-c`; without passwords), `sync`, `tail` (`-n`), `tee` (`-a`), `test` and `[` (`-e -f -d -h -L -s -z -n`, `= != -eq -ne -lt -le -gt -ge`, `! -a -o ( )`), `touch`, `true`, `false`, `uname` (`-a`), `uniq` (`-c`), `wc` (`-l`, `-w`, `-c`), `yes` | as listed |

## Tests

`cargo test -p tos` boots the system on TVM and checks, through the shell, processes, files and directories, pipes, redirections, preemption, `kill`, faults, files that outlive a boot, and the error values of common mistakes ([os/tests/boot.rs](tests/boot.rs)). [os/tests/posix.rs](tests/posix.rs) checks the calls from C programs. Its `calls_that_mean_little` makes 100 000 calls with arguments chosen at random from a fixed seed; the kernel must answer them all, and `tos::mkfs::check` must find nothing wrong with the disk after them. `a_million_calls_that_mean_little`, ignored by default, makes ten times as many. A conformance suite measured against POSIX itself is future work.
