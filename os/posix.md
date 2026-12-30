# Triune OS and POSIX

**Status:** Draft. Informative: where Triune OS and its C library stand against POSIX.1-2024. The interface itself is defined in [interface.md](interface.md).

Triune OS aims at POSIX compatibility so that C software can be ported to it ([ADR-0003](../docs/adr/0003-posix-and-binary-interop.md)). The first version, of milestone M4, covers what a shell and the core utilities need. This page lists, for each area, what exists, what differs, and what is missing. How much of it stands a test by others is in [Tests](#tests).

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
| Processes | `fork`, `execve`, `execv`, `execvp` (through `PATH`, and through `sh` for scripts), `_exit`, the environment (`environ`), `wait`, `waitpid`, `waitid`, `_Fork`, `getpid`, `getppid`, process groups and sessions (`setpgid`, `getpgid`, `getpgrp`, `killpg`, `setsid`, `getsid`), `WUNTRACED` and `WCONTINUED`, `posix_spawn` and `posix_spawnp` with their file actions (`addchdir` too) and attributes | The scheduling attributes of `posix_spawn` change nothing | `fexecve` |
| Signals | `kill`, `raise`, `sigaction`, `signal`, `sigprocmask`, `sigaltstack`, `sigsuspend`, `sigpending`, `sigwait`, `sigwaitinfo`, `sigtimedwait`, `siginterrupt`, `pause`, `alarm`, `SA_RESTART`, `SA_SIGINFO`, stopping and continuing, the `sigset_t` functions, `SIGPIPE`, `EINTR` | Signals 1 … 31; `sa_sigaction` is `sa_handler` by another name; `si_code` says 1 for every fault; a stack that overflows can be caught with `sigaltstack` | `sigqueue`, real-time signals, `setitimer` intervals |
| Files | `open`, `creat`, `close`, `read`, `write`, `lseek`, `dup`, `dup2`, `dup3`, `pread`, `pwrite`, `mkfifo`, `mknod` for fifos, `pipe`, `pipe2`, `fcntl`, `O_CLOEXEC`, `O_CLOFORK`, `O_NONBLOCK`, locks of a process and of an open file, `lockf`, `posix_fallocate`, `posix_fadvise`, `poll`, `ppoll`, `select`, `pselect`, `fstat`, `stat`, `lstat`, `rename`, `link`, `symlink`, `readlink`, `access`, `chmod`, `fchmod`, `chown`, `lchown`, `fchown`, `umask`, `ftruncate`, `truncate`, `remove`, the `…at` functions, `fsync`, `fdatasync`, `sync` | There are 81 locks in the system | asynchronous input and output |
| Directories | `mkdir`, `rmdir`, `unlink`, `chdir`, `getcwd`, `fchdir`, `opendir`, `fdopendir`, `readdir`, `rewinddir`, `dirfd`, `closedir`, `seekdir`, `telldir`, `scandir`, `posix_getdents`, `ftw`, `nftw` | | |
| Memory | `mmap`, `munmap`, `mprotect`, `msync`, `getpagesize`, `brk`, `sbrk`, `malloc`, `calloc`, `realloc`, `reallocarray`, `aligned_alloc`, `posix_memalign`, `free`, `shm_open`, `posix_madvise` | Memory is promised before it is given: `fork` and `brk` give `ENOMEM`, and no program ends later for lack of memory. `free` never merges blocks; small blocks are kept in lists by size. A page has 2187 trytes, and cannot be written and executed at once | `mlock`, typed memory |
| Users | owners, groups and modes, with the set-ID and sticky bits; `getuid`, `geteuid`, `getgid`, `getegid`, `setuid`, `setgid`, `setreuid`, `setregid`, `setresuid`, `setresgid`, `getresuid`, `getresgid`, `getgroups` and 27 groups; `/etc/passwd` and `/etc/group`; passwords in `/etc/shadow`, with `crypt`, whose method is `$5$` of Linux | `init`, `login` and `/etc/inittab` are not in POSIX | `utmpx`; `crypt` with DES |
| Time | `time`, `clock`, `times`, `clock_gettime`, `clock_settime`, `clock_getres`, `clock_nanosleep`, `nanosleep`, `sleep`, `gmtime`, `localtime`, `timegm`, `mktime`, `strftime`, `utimensat`, `futimens`, `st_atime`, `st_mtime`, `st_ctime` | Every time is UTC and files keep whole seconds; `st_atime` changes at the first read after a change, or once a day; sleeps end at the timer's ticks, every 20 000 ticks (20 ms) | time zones, `timer_create`, `getdate` |
| Terminals | a line discipline on `/dev/console` with `termios`: `tcgetattr`, `tcsetattr`, `tcflush`, `tcdrain`, `tcsendbreak`, `cfmakeraw`, canonical and noncanonical input, `ECHO`, `ISIG`, `ICRNL`, `VMIN` and `VTIME`; `isatty`; `ioctl`; Ctrl-C, Ctrl-\\ and Ctrl-Z signal the foreground group; job control with `SIGTTIN`, `SIGTTOU` and `TOSTOP`; `tcgetpgrp`, `tcsetpgrp`, `tcgetsid`; the window size with `TIOCGWINSZ` and `TIOCSWINSZ`, and `SIGWINCH`; pseudo-terminals: `posix_openpt`, `grantpt`, `unlockpt`, `ptsname`, `openpty`, `forkpty`, `login_tty`; `ttyname`, `ttyname_r`, `ctermid`; `/dev/tty`; `O_NOCTTY` | On the console `OPOST` and `ONLCR` are kept but change nothing, since the host's terminal does it; `ioctl` takes one pointer argument; a speed is kept and changes nothing | `tcflow`, `VEOL`, `VSTART`, `VSTOP` |
| System | `uname`, `sysinfo` (of Linux), `getrusage`, `nice`, `getpriority`, `setpriority`, `sysconf`, `pathconf`, `fpathconf`, `confstr`, `statvfs`, `getrlimit`, `setrlimit`, `syslog` | `getrusage` counts page faults, blocks of the disk, waits, lost turns and the time, which it does not divide between the program and the kernel; `setrlimit` accepts no other limits than those there are | `getentropy`, since the machine has no source of chance |
| Threads | `pthread_create`, `join`, `detach`, `exit`, `self`, `equal`, `once`, `atfork`, `kill` and `sigmask`; attributes for the stack and for detached threads; mutexes of three kinds, conditions, locks for readers and writers, barriers, spin locks, values of a thread with destructors, `pthread_cleanup_push`; `sigwait`; semaphores in memory (`sem_init`), also between processes, and with names (`sem_open`); the functions of `<threads.h>` | A stack has 27 pages if nobody says otherwise, and does not grow; one semaphore, mutex or condition works between processes without `pshared` ([ADR-0114](../docs/adr/0114-threads.md)) | `pthread_cancel`, so `_SC_THREADS` is −1; robust mutexes, priorities |

## The C library

| Header | Implemented |
|--------|-------------|
| `<stdio.h>` | `fopen`, `fdopen`, `freopen`, `fclose`, `popen`, `pclose`, `fflush`, `fseek`, `fseeko`, `ftell`, `ftello`, `rewind`, `fgetpos`, `fsetpos`, `setvbuf` and `setbuf`, whose buffers are not used, `tmpfile`, `tmpnam`, `flockfile` and its relatives, `fgetc`, `getc`, `getchar`, `fgets`, `getline`, `fputc`, `putc`, `putchar`, `fputs`, `puts`, `fread`, `fwrite`, `feof`, `ferror`, `fileno`, `printf`, `fprintf`, `sprintf`, `snprintf`, `vfprintf`, `vsnprintf`, `sscanf`, `vsscanf`, `perror`, `asprintf`, `dprintf`, `fmemopen`, `open_memstream`. `printf` knows every flag, a width and a precision, each a number or `*`, arguments with numbers (`%2$s`), every length, and every conversion but `n`; `sscanf` knows all but `p`. Digits are exact ([ADR-0095](../docs/adr/0095-floating-point-in-software.md)) |
| `<math.h>`, `<float.h>` | every function of C11, and `signgam`; the Bessel functions are missing. A `long double` is a `double`. Errors set `errno`; the flags of `<fenv.h>` are kept, but arithmetic raises none, and it always rounds to the nearest. There is no `<complex.h>` or `<tgmath.h>`. Not of POSIX: `<tmath.h>`, the text, the root and the `FMA` of `__tfloat` and `__tdouble` ([ADR-0104](../docs/adr/0104-ternary-real-types.md)) |
| `<stdlib.h>` | `malloc`, `calloc`, `realloc`, `free`, `exit`, `atexit`, `abort`, `atoi`, `atol`, `atoll`, `atof`, `strtod`, `strtof`, `strtold`, `strtol`, `strtoul`, `strtoll`, `strtoull`, `abs`, `labs`, `llabs`, `div`, `ldiv`, `qsort`, `qsort_r`, `bsearch`, `quick_exit`, `getsubopt`, `a64l`, `random` and `drand48` with their relatives, `rand`, `srand`, `rand_r`, `mkstemp`, `mkdtemp`, `realpath`, `system`, `getenv`, `setenv`, `unsetenv`, `putenv`; `environ` is in `<unistd.h>` |
| `<string.h>` | `strlen`, `strcmp`, `strncmp`, `strcpy`, `strncpy`, `strcat`, `strchr`, `strrchr`, `strstr`, `strdup`, `strndup`, `strnlen`, `strncat`, `strlcpy`, `strlcat`, `stpcpy`, `stpncpy`, `strspn`, `strcspn`, `strpbrk`, `strtok`, `strtok_r`, `strcoll`, `strxfrm`, `strerror`, `strerror_r`, `strsignal`, `memcpy`, `memmove`, `memset`, `memcmp`, `memchr`, `memccpy`, `memmem`; in `<strings.h>`, `strcasecmp`, `strncasecmp` and `ffs` |
| `<regex.h>` | `regcomp`, `regexec`, `regerror`, `regfree`, basic and extended; the turns of a repetition are not compared to choose the parts ([ADR-0092](../docs/adr/0092-utilities-regex-and-processes.md)) |
| `<glob.h>`, `<libgen.h>`, `<sys/times.h>` | `glob` and `globfree`; `basename` and `dirname`; `times` |
| `<setjmp.h>` | `setjmp`, `longjmp`, `sigsetjmp`, `siglongjmp`, `_setjmp`, `_longjmp` |
| `<assert.h>` | `assert`, `static_assert` |
| `<getopt.h>` | `getopt` with `optarg`, `optind`, `opterr`, `optopt`; also in `<unistd.h>` |
| `<ctype.h>` | the ASCII classes and `toupper`, `tolower` |
| `<locale.h>`, `<langinfo.h>` | `setlocale`, `localeconv`, `nl_langinfo`, for one locale, `C`, whose characters are UTF-8 ([ADR-0096](../docs/adr/0096-text-is-utf-8.md)); in POSIX a character of `C` is an octet |
| `<wchar.h>`, `<wctype.h>` | the conversions, the strings of wide characters, their input and output, `wprintf` and `wscanf` and their relatives, `wcsftime`, `wcwidth`, and the classes and cases of Unicode 15.0 |
| `<time.h>` | `time`, `clock_gettime`, `nanosleep`, `gmtime`, `gmtime_r`, `localtime`, `localtime_r`, `timegm`, `mktime`, `asctime`, `ctime` and their `_r`, `difftime`, `clock`, `strftime` with every conversion |
| `<sys/time.h>` | `gettimeofday`, which takes no time zone |
| `<signal.h>` | `kill`, `killpg`, `raise`, `sigaction`, `signal`, `siginterrupt`, `sigprocmask`, `sigpending`, `sigaltstack`, `sigsuspend`, `sigemptyset`, `sigfillset`, `sigaddset`, `sigdelset`, `sigismember`, `sig2str`, `str2sig` |
| `<crypt.h>` | `crypt`, also in `<unistd.h>`, and `crypt_checkpass` of OpenBSD |
| `<fnmatch.h>` | `fnmatch` with `FNM_PATHNAME`, `FNM_PERIOD`, `FNM_NOESCAPE` and `FNM_CASEFOLD` |
| `<threads.h>`, `<uchar.h>`, `<inttypes.h>`, `<fenv.h>`, `<search.h>`, `<ftw.h>`, `<iconv.h>`, `<libintl.h>`, `<syslog.h>`, `<endian.h>`, `<net/if.h>` | what POSIX has in them; `iconv` knows UTF-8, UTF-16, UTF-32, Latin-1 and ASCII; `gettext` gives the text that it gets; not of POSIX: `<ifaddrs.h>` |
| `<complex.h>`, `<stdatomic.h>`, `<dlfcn.h>`, `<aio.h>`, `<mqueue.h>`, `<ndbm.h>`, `<fmtmsg.h>`, `<monetary.h>`, `<nl_types.h>`, `<wordexp.h>`, `<utmpx.h>`, `<devctl.h>`, `<sys/ipc.h>` and those with it | missing ([ADR-0126](../docs/adr/0126-posix-by-the-edition-of-2024.md) says why) |
| `<sys/socket.h>`, `<sys/un.h>`, `<sys/uio.h>` | local streams with descriptors and `SO_PEERCRED` ([ADR-0098](../docs/adr/0098-local-sockets.md)); streams and datagrams of the network ([ADR-0117](../docs/adr/0117-the-network-in-the-kernel.md)); `readv` and `writev`, by a copy; no local datagrams, data out of band, `SO_RCVTIMEO` or other sizes of buffers |
| `<netinet/in.h>`, `<netinet/tcp.h>`, `<arpa/inet.h>`, `<netdb.h>` | IPv4 and `TCP_NODELAY`; names from `/etc/hosts` and with DNS ([ADR-0118](../docs/adr/0118-names-and-pages.md)), services from `/etc/services`, protocols, and `gethostent` and its kin; no IPv6 |
| `<poll.h>`, `<sys/select.h>`, `<pty.h>`, `<termios.h>`, `<spawn.h>`, `<sys/mman.h>` | the system interfaces above |
| `<pwd.h>`, `<grp.h>` | `getpwnam`, `getpwuid`, `getpwent`, `getpwnam_shadow` of OpenBSD, `getgrnam`, `getgrgid`, `getgrent` |
| `<limits.h>` | the limits of the integer types, `NAME_MAX`, `PATH_MAX`, `SYMLOOP_MAX`, `ARG_MAX`, `PIPE_BUF` and what `sysconf` gives |
| `<unistd.h>`, `<fcntl.h>`, `<sys/stat.h>`, `<sys/wait.h>`, `<dirent.h>`, `<signal.h>`, `<sys/utsname.h>` | the system interfaces above |

## Utilities

| Utilities | What differs or is missing |
|-----------|----------------------------|
| `sh` | commands, `\|`, `<`, `>`, `>>`, `&`, `;`, `&&`, `\|\|`, `!`, quotes, variables, `$?`, `$$`, `$!`, splitting, globbing, `if`, `while`, `for`, `until`, `case`, `{ }`, `( )`, functions, scripts in files, `$1` … `$@`, `$(…)`, `$((…))`, `<<`, `2>&1`, `cd`, `exec`, `exit`, `wait`, `export`, `unset`, `break`, `continue`, `read`, `return`, `set --`, `shift`, `umask`, `.`, `:`, `jobs`, `fg`, `bg`, `${NAME:-word}` and its relatives, `~`, `IFS`, `trap`, `set -e` and other options, `eval`, `getopts`, `readonly`, `command`, `type` ([sh.md](sh.md)); no aliases, `fc`, `times` or `ulimit` |
| Text: `awk` (`-F -f -v`), `cat` (`-u`), `cmp` (`-l -s`), `cut` (`-b -c -d -f -s`), `diff` (`-b -r -u -U`, and `-i -N -q -w`), `grep` (`-E -F -c -e -f -i -l -n -q -s -v -x`, and `-h -H -r -w`), `head` (`-n -c`), `sed` (`-E -n -e -f`), `sort` (`-b -c -f -k -m -n -o -r -t -u`), `tail` (`-c -f -n`), `tee` (`-a`), `tr` (`-c -d -s`), `uniq` (`-c -d -f -s -u`), `wc` (`-c -l -m -w`) | `awk` lets functions call each other 1000 deep; `cut -c`, `sort -k`, `tr`, `uniq -s` and `wc -m` count characters of UTF-8, and `tr -C` is `tr -c`; no `-c`, `-C` or `-e` of `diff`; `sort` has no `-d` and `-i`, and holds all lines in memory |
| Files: `basename`, `chmod` (`-R`; octal and `u+x` forms), `chown` (`-R`, `USER:GROUP`), `cp` (`-a -f -i -p -r -R`), `dirname`, `find`, `ln` (`-s`), `ls` (`-1 -a -A -d -F -i -l -r -R -S -t`), `mkdir` (`-m -p`), `mkfifo` (`-m`), `mv` (`-f -i`, and `-n`), `readlink`, `rm` (`-d -f -i -r`), `sync`, `tar`, `test` and `[`, `touch` (`-a -c -d -m -r`) | `chgrp`, `rmdir`, `df`, `du`, `dd`, `file`, `split` and `pax` are missing; `tar` is not in POSIX, but writes the format of `pax` |
| Others: `date` (`-r SECONDS`, `+FORMAT`), `echo` (`-n`), `env` (`-i`), `halt`, `id` (`-u -g -G -n`), `kill` (`-N`, `-NAME`, `-s NAME`, `-l`), `make` (`-e -f -i -k -n -q -r -S -s -t`, and `-B -C`), `login` (`-a -w`), `man` (`-k`), `nice` (`-n`), `renice` (`-n`, processes only), `passwd` (`-d`), `printf`, `ps` (`-a -A -d -e -f -g -l -o -p -t -u -U`), `pwd`, `sleep`, `stty`, `su` (`-c`), `true`, `false`, `tty`, `uname` (`-a`), `useradd` and its kind, `xargs` (`-I -L -n -s -t`, and `-0 -r`), `yes` | `halt`, `login`, `passwd` and `useradd`, `usermod`, `userdel`, `groupadd` and `groupdel` are not in POSIX; `make` has no rules of its own; `ps` shows the name of a program for its arguments; `bc`, `ed`, `expr`, `join`, `nohup`, `paste`, `time`, `who` and others are missing |

## Tests

`cargo test -p tos` boots the system on TVM and checks, through the shell, processes, files and directories, pipes, redirections, preemption, `kill`, faults, files that outlive a boot, and the error values of common mistakes ([os/tests/boot.rs](tests/boot.rs)). [os/tests/posix.rs](tests/posix.rs) checks the calls from C programs. Its `calls_that_mean_little` makes 100 000 calls with arguments chosen at random from a fixed seed; the kernel must answer them all, and `tos::mkfs::check` must find nothing wrong with the disk after them. `a_million_calls_that_mean_little`, ignored by default, makes ten times as many. [os/tests/utilities.rs](tests/utilities.rs) runs scripts that use the utilities, and compares what they write with what the same scripts write on Linux with those of GNU.

### os-test

[os-test](https://sortix.org/os-test/) is a suite for POSIX.1-2024 that others wrote ([ADR-0126](../docs/adr/0126-posix-by-the-edition-of-2024.md)). [os/tests/os_test](tests/os_test/README.md) runs it, but for its two suites that only look at headers. The counts are those that `cargo test` finds, and it fails if they are not these:

| Suite | Good | Bad | No program | Not rated | Share |
|-------|-----:|----:|-----------:|----------:|------:|
| `basic` | 1010 | 6 | 171 | 0 | 85% |
| `fnmatch` | 61 | 6 | 0 | 0 | 91% |
| `io` | 55 | 0 | 0 | 0 | 100% |
| `limits` | 124 | 1 | 1 | 0 | 98% |
| `malloc` | 3 | 0 | 0 | 0 | 100% |
| `paths` | 48 | 0 | 0 | 0 | 100% |
| `process` | 24 | 0 | 0 | 0 | 100% |
| `pty` | 28 | 1 | 0 | 0 | 96% |
| `regex` | 89 | 7 | 0 | 0 | 92% |
| `signal` | 31 | 0 | 0 | 1 | 100% |
| `stdio` | 25 | 0 | 0 | 0 | 100% |
| `udp` | 83 | 27 | 0 | 97 | 75% |
| `unix` | 262 | 11 | 0 | 0 | 95% |
| **all** | 1843 | 59 | 172 | 98 | 88% |

*No program* means that Triune OS lacks a function or a header that the test uses. *Not rated* are the tests whose result os-test itself does not judge. They do not count in the share.

`os/tests/os_test/known.txt` names each test that is not good. The bad ones have these reasons:

| Tests | Reason |
|-------|--------|
| `fnmatch/utf8-invalid…`, `regex/utf8-invalid…` | an octet that is no UTF-8 matches `.` and `?` here, by decision ([ADR-0096](../docs/adr/0096-text-is-utf-8.md)) |
| `udp/…wan…`, `…broadcast…`, `…lan…` | the machines of the test have no cable, and there is no way to a broadcast |
| `udp/…shutdown…send` | standard output is written line by line, also to a file, so two lines come in the other order. C wants a full buffer there |
| `udp/…so-reuseaddr-both`, `udp/trio…`, `udp/sendto-loopback-0…` | `SO_REUSEADDR` changes nothing, a datagram that came before `connect` is still read, and port 0 is `EINVAL` |
| `unix/…poll`, `pty/pty-hup-poll` | `poll` says `POLLHUP` without `POLLERR` for a socket without a connection, and for one whose two sides shut down only reading; for a master whose slave was closed, the test finds no `POLLHUP` |
| `unix/…getpeername`, `…setsockopt…` | the name of the other side is still known after it closed, and options may be set after `shutdown` |
| `unix/socketpair-send-recv-waitall-signal`, `unix/socketpair-server-close-client-send` | a signal ends a `recv` that waits for all in another way; and of the second, the text that is expected has a line that the test does not write |
| the rest | IPv6, `crypt` with DES, robust mutexes, the clock of another thread, data out of band, `GETENTROPY_MAX`; `SIGWINCH` for a size that is the same; which turn of a repetition the parts of a match come from ([ADR-0092](../docs/adr/0092-utilities-regex-and-processes.md)) |
