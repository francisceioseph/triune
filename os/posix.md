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
| Processes | `fork`, `execve`, `execv`, `execvp` (through `PATH`, and through `sh` for scripts), `_exit`, the environment (`environ`), `wait`, `waitpid`, `getpid`, `getppid`, process groups and sessions (`setpgid`, `getpgid`, `getpgrp`, `killpg`, `setsid`, `getsid`), `WUNTRACED` and `WCONTINUED`, `posix_spawn` and `posix_spawnp` with their file actions (`addchdir` too) and attributes | `posix_spawn` has no scheduling attributes | `vfork`, `waitid` |
| Signals | `kill`, `raise`, `sigaction`, `signal`, `sigprocmask`, `sigaltstack`, `sigsuspend`, `sigpending`, `sigwait`, `sigwaitinfo`, `sigtimedwait`, `siginterrupt`, `pause`, `alarm`, `SA_RESTART`, `SA_SIGINFO`, stopping and continuing, the `sigset_t` functions, `SIGPIPE`, `EINTR` | Signals 1 … 31; `sa_sigaction` is `sa_handler` by another name; `si_code` says 1 for every fault; a stack that overflows can be caught with `sigaltstack` | `sigqueue`, real-time signals, `setitimer` intervals |
| Files | `open`, `creat`, `close`, `read`, `write`, `lseek`, `dup`, `dup2`, `dup3`, `pipe`, `pipe2`, `fcntl`, `O_CLOEXEC`, `O_NONBLOCK`, `poll`, `ppoll`, `select`, `pselect`, `fstat`, `stat`, `lstat`, `rename`, `link`, `symlink`, `readlink`, `access`, `chmod`, `fchmod`, `chown`, `lchown`, `fchown`, `umask`, `ftruncate`, `truncate`, `remove`, the `…at` functions, `fsync`, `fdatasync`, `sync` | `fcntl` has no record locks | `mkfifo`, `lockf` |
| Directories | `mkdir`, `rmdir`, `unlink`, `chdir`, `getcwd`, `fchdir`, `opendir`, `fdopendir`, `readdir`, `rewinddir`, `dirfd`, `closedir` | | `seekdir`, `telldir`, `scandir`, `nftw` |
| Memory | `mmap`, `munmap`, `mprotect`, `msync`, `getpagesize`, `brk`, `sbrk`, `malloc`, `calloc`, `realloc`, `free` | Memory is promised before it is given: `fork` and `brk` give `ENOMEM`, and no program ends later for lack of memory. `free` never merges blocks; small blocks are kept in lists by size. A page has 2187 trytes, and cannot be written and executed at once | `mlock`, `shm_open`, `posix_madvise` |
| Users | owners, groups and modes, with the set-ID and sticky bits; `getuid`, `geteuid`, `getgid`, `getegid`, `setuid`, `setgid`, `setreuid`, `setregid`, `getgroups` and 27 groups; `/etc/passwd` and `/etc/group`; passwords in `/etc/shadow`, with `crypt`, whose method is `$5$` of Linux | `init`, `login` and `/etc/inittab` are not in POSIX | supplementary groups, `seteuid`, `setegid`, access control lists |
| Time | `time`, `clock`, `times`, `clock_gettime`, `nanosleep`, `sleep`, `gmtime`, `localtime`, `timegm`, `mktime`, `strftime`, `utimensat`, `futimens`, `st_atime`, `st_mtime`, `st_ctime` | Every time is UTC and files keep whole seconds; `st_atime` changes at the first read after a change, or once a day; sleeps end at the timer's ticks, every 20 000 ticks (20 ms) | time zones, `setitimer` |
| Terminals | a line discipline on `/dev/console` with `termios`: `tcgetattr`, `tcsetattr`, `tcflush`, `cfmakeraw`, canonical and noncanonical input, `ECHO`, `ISIG`, `ICRNL`, `VMIN` and `VTIME`; `isatty`; `ioctl`; Ctrl-C, Ctrl-\\ and Ctrl-Z signal the foreground group; job control with `SIGTTIN`, `SIGTTOU` and `TOSTOP`; `tcgetpgrp`, `tcsetpgrp`, `tcgetsid`; the window size with `TIOCGWINSZ` and `TIOCSWINSZ`, and `SIGWINCH`; pseudo-terminals: `posix_openpt`, `grantpt`, `unlockpt`, `ptsname`, `openpty`, `forkpty`, `login_tty`; `ttyname`; `/dev/tty`; `O_NOCTTY` | On the console `OPOST` and `ONLCR` are kept but change nothing, since the host's terminal does it; `ioctl` takes one pointer argument | `tcdrain`, `tcsendbreak`, `tcflow`, speeds other than 38400, `VEOL`, `VSTART`, `VSTOP`, `ttyname_r`, `ctermid` |
| System | `uname`, `sysinfo` (of Linux), `getrusage`, `nice`, `getpriority`, `setpriority`, `sysconf`, `pathconf`, `fpathconf` | `getrusage` counts page faults, blocks of the disk, waits, lost turns and the time, which it does not divide between the program and the kernel | `confstr` |
| Threads | `pthread_create`, `join`, `detach`, `exit`, `self`, `equal`, `once`, `atfork`, `kill` and `sigmask`; attributes for the stack and for detached threads; mutexes of three kinds, conditions, locks for readers and writers, barriers, spin locks, values of a thread with destructors, `pthread_cleanup_push`; `sigwait`; semaphores in memory (`sem_init`), also between processes | A stack has 27 pages if nobody says otherwise, and does not grow; one semaphore, mutex or condition works between processes without `pshared` ([ADR-0114](../docs/adr/0114-threads.md)) | `pthread_cancel`, so `_SC_THREADS` is −1; robust mutexes, priorities, `sem_open` |

## The C library

| Header | Implemented |
|--------|-------------|
| `<stdio.h>` | `fopen`, `fdopen`, `freopen`, `fclose`, `popen`, `pclose`, `fflush`, `fseek`, `fseeko`, `ftell`, `ftello`, `rewind`, `fgetpos`, `fsetpos`, `setvbuf` and `setbuf`, whose buffers are not used, `tmpfile`, `tmpnam`, `flockfile` and its relatives, `fgetc`, `getc`, `getchar`, `fgets`, `getline`, `fputc`, `putc`, `putchar`, `fputs`, `puts`, `fread`, `fwrite`, `feof`, `ferror`, `fileno`, `printf`, `fprintf`, `sprintf`, `snprintf`, `vfprintf`, `vsnprintf`, `sscanf`, `vsscanf`, `perror`. `printf` knows every flag, a width and a precision, each a number or `*`, every length, and every conversion but `n`; `sscanf` knows all but `p`. Digits are exact ([ADR-0095](../docs/adr/0095-floating-point-in-software.md)) |
| `<math.h>`, `<float.h>` | every function of C11, and `signgam`; the Bessel functions are missing. A `long double` is a `double`. Errors set `errno`; there is no `<fenv.h>`, `<complex.h>` or `<tgmath.h>`. Not of POSIX: `<tmath.h>`, the text, the root and the `FMA` of `__tfloat` and `__tdouble` ([ADR-0104](../docs/adr/0104-ternary-real-types.md)) |
| `<stdlib.h>` | `malloc`, `calloc`, `realloc`, `free`, `exit`, `atexit`, `abort`, `atoi`, `atol`, `atoll`, `atof`, `strtod`, `strtof`, `strtold`, `strtol`, `strtoul`, `strtoll`, `strtoull`, `abs`, `labs`, `llabs`, `div`, `ldiv`, `qsort`, `bsearch`, `rand`, `srand`, `rand_r`, `mkstemp`, `mkdtemp`, `realpath`, `system`, `getenv`, `setenv`, `unsetenv`, `putenv`; `environ` is in `<unistd.h>` |
| `<string.h>` | `strlen`, `strcmp`, `strncmp`, `strcpy`, `strncpy`, `strcat`, `strchr`, `strrchr`, `strstr`, `strdup`, `strndup`, `strnlen`, `strncat`, `strlcpy`, `strlcat`, `stpcpy`, `stpncpy`, `strspn`, `strcspn`, `strpbrk`, `strtok`, `strtok_r`, `strcoll`, `strxfrm`, `strerror`, `strerror_r`, `strsignal`, `memcpy`, `memmove`, `memset`, `memcmp`, `memchr`, `memccpy`, `memmem`; in `<strings.h>`, `strcasecmp`, `strncasecmp` and `ffs` |
| `<regex.h>` | `regcomp`, `regexec`, `regerror`, `regfree`, basic and extended; the turns of a repetition are not compared to choose the parts ([ADR-0092](../docs/adr/0092-utilities-regex-and-processes.md)) |
| `<glob.h>`, `<libgen.h>`, `<sys/times.h>` | `glob` and `globfree`; `basename` and `dirname`; `times` |
| `<setjmp.h>` | `setjmp`, `longjmp`, `_setjmp`, `_longjmp` |
| `<assert.h>` | `assert`, `static_assert` |
| `<getopt.h>` | `getopt` with `optarg`, `optind`, `opterr`, `optopt`; also in `<unistd.h>` |
| `<ctype.h>` | the ASCII classes and `toupper`, `tolower` |
| `<locale.h>`, `<langinfo.h>` | `setlocale`, `localeconv`, `nl_langinfo`, for one locale, `C`, whose characters are UTF-8 ([ADR-0096](../docs/adr/0096-text-is-utf-8.md)); in POSIX a character of `C` is an octet |
| `<wchar.h>`, `<wctype.h>` | the conversions, the strings of wide characters, their input and output, `wprintf` and its relatives, `wcwidth`, and the classes and cases of Unicode 15.0; `wscanf` and its relatives and `wcsftime` are missing |
| `<time.h>` | `time`, `clock_gettime`, `nanosleep`, `gmtime`, `gmtime_r`, `localtime`, `localtime_r`, `timegm`, `mktime`, `asctime`, `ctime` and their `_r`, `difftime`, `clock`, `strftime` with every conversion |
| `<sys/time.h>` | `gettimeofday`, which takes no time zone |
| `<signal.h>` | `kill`, `killpg`, `raise`, `sigaction`, `signal`, `siginterrupt`, `sigprocmask`, `sigpending`, `sigaltstack`, `sigsuspend`, `sigemptyset`, `sigfillset`, `sigaddset`, `sigdelset`, `sigismember`, `sig2str`, `str2sig` |
| `<crypt.h>` | `crypt`, also in `<unistd.h>`, and `crypt_checkpass` of OpenBSD |
| `<fnmatch.h>` | `fnmatch` with `FNM_PATHNAME`, `FNM_PERIOD` and `FNM_NOESCAPE` |
| `<sys/socket.h>`, `<sys/un.h>`, `<sys/uio.h>` | local streams with descriptors and `SO_PEERCRED` ([ADR-0098](../docs/adr/0098-local-sockets.md)); streams and datagrams of the network ([ADR-0117](../docs/adr/0117-the-network-in-the-kernel.md)); `readv` and `writev`, by a copy; no local datagrams, no `SO_LINGER`, `SO_RCVTIMEO` or sizes of buffers |
| `<netinet/in.h>`, `<netinet/tcp.h>`, `<arpa/inet.h>`, `<netdb.h>` | IPv4 and `TCP_NODELAY`; names from `/etc/hosts` and with DNS ([ADR-0118](../docs/adr/0118-names-and-pages.md)), services from `/etc/services`; no IPv6, no `gethostent` and its kin |
| `<poll.h>`, `<sys/select.h>`, `<pty.h>`, `<termios.h>`, `<spawn.h>`, `<sys/mman.h>` | the system interfaces above |
| `<pwd.h>`, `<grp.h>` | `getpwnam`, `getpwuid`, `getpwent`, `getpwnam_shadow` of OpenBSD, `getgrnam`, `getgrgid`, `getgrent` |
| `<limits.h>` | the limits of the integer types, `NAME_MAX`, `PATH_MAX`, `SYMLOOP_MAX`, `ARG_MAX`, `PIPE_BUF` and what `sysconf` gives |
| `<unistd.h>`, `<fcntl.h>`, `<sys/stat.h>`, `<sys/wait.h>`, `<dirent.h>`, `<signal.h>`, `<sys/utsname.h>` | the system interfaces above |

## Utilities

| Utilities | What differs or is missing |
|-----------|----------------------------|
| `sh` | commands, `\|`, `<`, `>`, `>>`, `&`, `;`, `&&`, `\|\|`, `!`, quotes, variables, `$?`, `$$`, `$!`, splitting, globbing, `if`, `while`, `for`, `until`, `case`, `{ }`, `( )`, functions, scripts in files, `$1` … `$@`, `$(…)`, `$((…))`, `<<`, `2>&1`, `cd`, `exec`, `exit`, `wait`, `export`, `unset`, `break`, `continue`, `read`, `return`, `set --`, `shift`, `umask`, `.`, `:`, `jobs`, `fg`, `bg`, `${NAME:-word}` and its relatives, `~`, `IFS`, `trap`, `set -e` and other options, `eval`, `getopts`, `readonly`, `command`, `type` ([sh.md](sh.md)); no aliases, `fc`, `times` or `ulimit` |
| Text: `awk` (`-F -f -v`), `cat` (`-u`), `cmp` (`-l -s`), `cut` (`-b -c -d -f -s`), `diff` (`-b -r -u -U`, and `-i -N -q -w`), `grep` (`-E -F -c -e -f -i -l -n -q -s -v -x`, and `-h -H -r -w`), `head` (`-n -c`), `sed` (`-E -n -e -f`), `sort` (`-b -c -f -k -m -n -o -r -t -u`), `tail` (`-c -f -n`), `tee` (`-a`), `tr` (`-c -d -s`), `uniq` (`-c -d -f -s -u`), `wc` (`-c -l -m -w`) | `awk` lets functions call each other 1000 deep; `cut -c`, `sort -k`, `tr`, `uniq -s` and `wc -m` count characters of UTF-8, and `tr -C` is `tr -c`; no `-c`, `-C` or `-e` of `diff`; `sort` has no `-d` and `-i`, and holds all lines in memory |
| Files: `basename`, `chmod` (`-R`; octal and `u+x` forms), `chown` (`-R`, `USER:GROUP`), `cp` (`-a -f -i -p -r -R`), `dirname`, `find`, `ln` (`-s`), `ls` (`-1 -a -A -d -F -i -l -r -R -S -t`), `mkdir` (`-m -p`), `mv` (`-f -i`, and `-n`), `readlink`, `rm` (`-d -f -i -r`), `sync`, `tar`, `test` and `[`, `touch` (`-a -c -d -m -r`) | `chgrp`, `rmdir`, `mkfifo`, `df`, `du`, `dd`, `file`, `split` and `pax` are missing; `tar` is not in POSIX, but writes the format of `pax` |
| Others: `date` (`-r SECONDS`, `+FORMAT`), `echo` (`-n`), `env` (`-i`), `halt`, `id` (`-u -g -G -n`), `kill` (`-N`, `-NAME`, `-s NAME`, `-l`), `make` (`-e -f -i -k -n -q -r -S -s -t`, and `-B -C`), `login` (`-a -w`), `man` (`-k`), `nice` (`-n`), `renice` (`-n`, processes only), `passwd` (`-d`), `printf`, `ps` (`-a -A -d -e -f -g -l -o -p -t -u -U`), `pwd`, `sleep`, `stty`, `su` (`-c`), `true`, `false`, `tty`, `uname` (`-a`), `useradd` and its kind, `xargs` (`-I -L -n -s -t`, and `-0 -r`), `yes` | `halt`, `login`, `passwd` and `useradd`, `usermod`, `userdel`, `groupadd` and `groupdel` are not in POSIX; `make` has no rules of its own; `ps` shows the name of a program for its arguments; `bc`, `ed`, `expr`, `join`, `nohup`, `paste`, `time`, `who` and others are missing |

## Tests

`cargo test -p tos` boots the system on TVM and checks, through the shell, processes, files and directories, pipes, redirections, preemption, `kill`, faults, files that outlive a boot, and the error values of common mistakes ([os/tests/boot.rs](tests/boot.rs)). [os/tests/posix.rs](tests/posix.rs) checks the calls from C programs. Its `calls_that_mean_little` makes 100 000 calls with arguments chosen at random from a fixed seed; the kernel must answer them all, and `tos::mkfs::check` must find nothing wrong with the disk after them. `a_million_calls_that_mean_little`, ignored by default, makes ten times as many. [os/tests/utilities.rs](tests/utilities.rs) runs scripts that use the utilities, and compares what they write with what the same scripts write on Linux with those of GNU. A conformance suite measured against POSIX itself is future work.
