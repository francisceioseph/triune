/* console.c: the console driver and its line discipline.

   Input arrives by interrupt (source 1, spec §9.8) into a buffer. When the
   buffer is full, or the host's input has ended, the driver disables the
   source, so that a pending source cannot interrupt forever. Output goes
   straight to TX. The size of the terminal comes from ROWS and COLUMNS,
   read again at each timer tick (ADR-0046).

   The line discipline follows a struct termios (ADR-0047). In canonical
   mode, the default, it handles erase (VERASE, and backspace 8), kill
   (VKILL) and end of file (VEOF), and makes a line readable when it ends.
   Otherwise each octet is readable as it arrives, and VMIN and VTIME say
   how long a read waits. With ISIG, VINTR, VQUIT and VSUSP signal the
   foreground group; with ICRNL, a carriage return arrives as a new line.

   Input is echoed, with ECHO, when a program waits for it. What is typed
   ahead, while no program reads, is echoed when it is read: so the
   transcript of a session shows each command after the prompt that reads
   it. */
#include "kernel.h"

#define TX ((volatile word *)(word)-2187)
#define RX ((volatile word *)(word)-2184)
#define ROWS ((volatile word *)(word)-2181)
#define COLUMNS ((volatile word *)(word)-2178)
#define PENDING ((volatile word *)(word)-8748)
#define ENABLE ((volatile word *)(word)-8745)
#define SIZE 512
#define BACKSPACE 8
#define TCGETS 21505              /* 0x5401 */
#define TCSETS 21506
#define TCSETSW 21507
#define TCSETSF 21508
#define TCFLSH 21515              /* 0x540B */
#define TIOCSCTTY 21518           /* 0x540E */
#define TIOCGPGRP 21519           /* 0x540F */
#define TIOCSPGRP 21520           /* 0x5410 */
#define TIOCGWINSZ 21523          /* 0x5413 */
#define TIOCSWINSZ 21524          /* 0x5414 */
#define TIOCNOTTY 21538           /* 0x5422 */
#define TIOCGSID 21545            /* 0x5429 */
#define SIGHUP 1
#define SIGINT 2
#define SIGQUIT 3
#define SIGCONT 18
#define SIGTSTP 20
#define SIGTTIN 21
#define SIGTTOU 22
#define SIGWINCH 28

/* struct termios: four flags of 4 octets, c_line, and NCCS characters. */
#define NCCS 19
#define TERMIOS_SIZE 36
#define VINTR 0
#define VQUIT 1
#define VERASE 2
#define VKILL 3
#define VEOF 4
#define VTIME 5
#define VMIN 6
#define VSUSP 10
#define ICRNL 256                 /* c_iflag 0400 */
#define ISIG 1                    /* c_lflag */
#define ICANON 2
#define ECHO 8
#define TOSTOP 256                /* 0400 */

static char buf[SIZE];
static word r;            /* the next octet to read */
static word w;            /* the end of what can be read */
static word e;            /* the end of what has been typed */
static word ended;        /* the host's input has ended */
static word echoed;       /* the end of what has been echoed */
static word waiting;      /* a process sleeps in consoleread */
static word session;      /* the session whose terminal it is, or 0 (ADR-0088) */
static word foreground;   /* the group that may read, and that Ctrl-C signals, or 0 */
static word rows;         /* the size that TIOCGWINSZ gives */
static word columns;
static word host_rows;    /* what ROWS and COLUMNS showed last */
static word host_columns;

/* The termios, as TCGETS gives it, and the flags the driver tests. */
static word iflag;
static word oflag;
static word cflag;
static word lflag;
static word cc[NCCS];
static word icrnl;
static word isig;
static word canonical;
static word echoing;

/* Whether bit b, a power of two, is set in the flags v. */
static word has(word v, word b) {
    return (v / b) % 2;
}

static void decode_flags(void) {
    icrnl = has(iflag, ICRNL);
    isig = has(lflag, ISIG);
    canonical = has(lflag, ICANON);
    echoing = has(lflag, ECHO);
}

/* Takes the size from ROWS and COLUMNS; 0 there means unknown, and gives
   24 by 80 (ADR-0046). */
static void size_from_host(void) {
    host_rows = *ROWS;
    host_columns = *COLUMNS;
    rows = host_rows;
    columns = host_columns;
    if (rows <= 0)
        rows = 24;
    if (columns <= 0)
        columns = 80;
}

void consoleinit(void) {
    r = 0;
    w = 0;
    e = 0;
    ended = 0;
    echoed = 0;
    waiting = 0;
    size_from_host();
    /* Linux's defaults: ICRNL|IXON; OPOST|ONLCR; CS8|CREAD|B38400;
       ISIG|ICANON|ECHO|ECHOE|ECHOK|IEXTEN. */
    iflag = 1280;
    oflag = 5;
    cflag = 191;
    lflag = 32827;
    for (word i = 0; i < NCCS; i++)
        cc[i] = 0;
    cc[VINTR] = 3;
    cc[VQUIT] = 28;
    cc[VERASE] = 127;
    cc[VKILL] = 21;
    cc[VEOF] = 4;
    cc[VMIN] = 1;
    cc[VSUSP] = 26;
    decode_flags();
}

/* At each timer tick: wakes a reader that waits with a timeout, and when
   the host's terminal has changed size, takes the new size and sends
   SIGWINCH to the foreground group. */
void consoletick(void) {
    if (waiting)
        wakeup(&r);
    if (*ROWS == host_rows && *COLUMNS == host_columns)
        return;
    size_from_host();
    if (foreground > 0)
        signal_group(foreground, SIGWINCH);
}

/* Whether c ends input in canonical mode. */
static word is_eof(word c) {
    return (word)(canonical && c == cc[VEOF] && c != 0);
}

static void echo(word c) {
    if (echoing && !is_eof(c))
        kputc(c);
}

static void echo_erase(void) {
    if (echoing) {
        kputc(BACKSPACE);
        kputc(' ');
        kputc(BACKSPACE);
    }
}

/* Whether source 1 is pending: trit 1 of PENDING. */
static word input_pending(void) {
    word p = *PENDING;
    if ((p >> 1) - ((p >> 2) << 1) == 1)
        return 1;
    return 0;
}

/* Whether a read would not wait: input to read, or its end. In
   canonical mode, input becomes readable a line at a time. */
word console_readable(void) {
    return r != w || ended;
}

/* Drops the input that has not been read. */
static void flush_input(void) {
    r = e;
    w = e;
    echoed = e;
    if (!ended)
        source_enable(SOURCE_CONSOLE, 1);
}

/* The signal that octet c sends, or 0. */
static word key_signal(word c) {
    if (!isig || c == 0)
        return 0;
    return c == cc[VINTR] ? (word)SIGINT : c == cc[VQUIT] ? (word)SIGQUIT
           : c == cc[VSUSP] ? (word)SIGTSTP : 0;
}

/* Whether p may use the terminal now, as only the foreground group of its
   session may. If it may not, its group gets the signal s, SIGTTIN or SIGTTOU,
   which stops it: returns −ERESTART. One that refuses SIGTTIN, or whose group
   nobody would continue, gets −EIO; one that refuses SIGTTOU may. */
static word may_use(struct proc *p, word s) {
    if (session == 0 || p->sid != session || foreground == 0 || p->pgid == foreground)
        return 0;
    if (signal_refused(p, s))
        return s == SIGTTOU ? 0 : -EIO;
    if (orphaned(p->pgid, p->sid))
        return -EIO;
    signal_group(p->pgid, s);
    return -ERESTART;
}

/* The leader of session sid ended, or gives its terminal up: the foreground
   group hears of it, and the terminal is free. */
void console_hangup(word sid) {
    if (session != sid)
        return;
    word group = foreground;
    session = 0;
    foreground = 0;
    if (group > 0) {
        signal_group(group, SIGHUP);
        signal_group(group, SIGCONT);
    }
}

/* Takes the input that has arrived, until the buffer is full. */
void consoleintr(void) {
    while (input_pending()) {
        if (e - r >= SIZE) {
            source_enable(SOURCE_CONSOLE, 0);        /* full: consoleread enables it again */
            return;
        }
        word c = *RX;
        *RX = 0;
        if (c == -1) {
            ended = 1;
            w = e;
            source_enable(SOURCE_CONSOLE, 0);
            wakeup(&r);
            return;
        }
        if (c == '\r' && icrnl)
            c = '\n';
        word s = key_signal(c);
        if (s != 0) {
            /* The line typed so far is dropped, and the foreground group
               gets SIGINT, SIGQUIT or SIGTSTP (ADR-0045). */
            e = w;
            if (echoed > e)
                echoed = e;
            if (echoing) {
                kputc('^');
                kputc(s == SIGINT ? (word)'C' : s == SIGQUIT ? (word)'\\' : (word)'Z');
                kputc('\n');
            }
            if (foreground > 0)
                signal_group(foreground, s);
        } else if (canonical && (c == BACKSPACE || (c != 0 && c == cc[VERASE]))) {
            if (e != w) {
                e--;
                if (echoed > e) {
                    echoed = e;
                    echo_erase();
                }
            }
        } else if (canonical && c != 0 && c == cc[VKILL]) {
            while (e != w && buf[(e - 1) % SIZE] != '\n') {
                e--;
                if (echoed > e) {
                    echoed = e;
                    echo_erase();
                }
            }
        } else {
            buf[e % SIZE] = (char)(int)c;
            e++;
            if (waiting && echoed == e - 1) {
                echo(c);
                echoed = e;
            }
            if (!canonical || c == '\n' || is_eof(c) || e - r == SIZE) {
                w = e;
                wakeup(&r);
            }
        }
    }
}

/* Echoes what was typed ahead, up to the end of the line that starts at
   r, or all of it if no line is complete. Without ECHO, it echoes
   nothing and keeps the rest to echo when it is read. */
static void echo_ahead(void) {
    if (echoed < r)
        echoed = r;
    if (!echoing)
        return;                 /* echoed when read, if echo comes back */
    word stop = e;
    for (word i = r; i < w; i++) {
        if (buf[i % SIZE] == '\n' || is_eof((word)buf[i % SIZE])) {
            stop = i + 1;
            break;
        }
    }
    while (echoed < stop) {
        echo((word)buf[echoed % SIZE]);
        echoed++;
    }
}

/* Takes the next readable octet to user address dst. */
static word take(struct proc *p, word dst) {
    tryte t = (tryte)(int)buf[r % SIZE];
    r++;
    if (!ended)
        source_enable(SOURCE_CONSOLE, 1);
    if (copyout(p->space, dst, &t, 1) < 0)
        return -EFAULT;
    return 0;
}

/* The ticks of VTIME, in tenths of a second. */
static word vtime_ticks(void) {
    return cc[VTIME] * (clock_frequency() / 10);
}

/* Reads in noncanonical mode, as VMIN and VTIME say (ADR-0047):
   - VMIN 0, VTIME 0: what has arrived, perhaps nothing;
   - VMIN 0, VTIME t: waits up to t tenths of a second for one octet;
   - VMIN m, VTIME 0: waits for m octets, or n if fewer;
   - VMIN m, VTIME t: waits for one octet, then for m, or until t tenths
     pass with nothing new. */
static word read_raw(struct proc *p, word dst, word n) {
    word vmin = cc[VMIN];
    word vtime = cc[VTIME];
    word need = vmin;
    if (need > n)
        need = n;
    word deadline = 0;
    if (vtime > 0 && vmin == 0)
        deadline = sbi_time() + vtime_ticks();
    word got = 0;
    echo_ahead();
    while (got < n) {
        if (r == w) {
            if (ended || (vmin == 0 && (vtime == 0 || got > 0)))
                break;
            if (vmin > 0 && got >= need)
                break;
            if (deadline != 0 && sbi_time() >= deadline)
                break;
            if (interrupted(p)) {
                if (got > 0)
                    break;
                return -ERESTART;
            }
            echo_ahead();
            waiting = 1;
            sleep(&r);
            waiting = 0;
            echo_ahead();
            continue;
        }
        if (take(p, dst) < 0)
            return got > 0 ? got : -EFAULT;
        dst++;
        got++;
        if (vmin > 0 && vtime > 0)
            deadline = sbi_time() + vtime_ticks();
    }
    return got;
}

/* Reads at most n octets to user address dst: in canonical mode, up to
   the end of a line. Returns 0 at the end of input. */
word consoleread(word dst, word n) {
    struct proc *p = myproc();
    word may = may_use(p, SIGTTIN);
    if (may < 0)
        return may;
    if (!canonical)
        return read_raw(p, dst, n);
    word want = n;
    echo_ahead();
    while (n > 0) {
        while (r == w) {
            if (ended)
                return want - n;
            if (interrupted(p))
                return want > n ? want - n : -ERESTART;
            echo_ahead();
            waiting = 1;
            sleep(&r);
            waiting = 0;
            echo_ahead();
            if (!canonical)
                return want - n;
        }
        word c = (word)buf[r % SIZE];
        if (is_eof(c)) {
            if (n == want)
                r++;            /* else keep it: the next read returns 0 */
            if (!ended)
                source_enable(SOURCE_CONSOLE, 1);
            break;
        }
        if (take(p, dst) < 0)
            return -EFAULT;
        dst++;
        n--;
        if (c == '\n')
            break;
    }
    return want - n;
}

/* Writes n octets from user address src. Output is not processed: OPOST
   and ONLCR are kept for TCGETS, and the host's terminal starts a new
   line on a new line. */
word consolewrite(word src, word n) {
    struct proc *p = myproc();
    word may = has(lflag, TOSTOP) ? may_use(p, SIGTTOU) : 0;
    if (may < 0)
        return may;
    tryte chunk[128];
    word done = 0;
    while (done < n) {
        word m = n - done;
        if (m > 128)
            m = 128;
        if (copyin(p->space, chunk, src + done, m) < 0)
            return done > 0 ? done : -EFAULT;
        for (word i = 0; i < m; i++) {
            if (chunk[i] < 0 || chunk[i] > 255)
                return done > 0 ? done : -EINVAL;
            kputc((word)chunk[i]);
            done++;
        }
    }
    return done;
}

/* Copies n octets of value v, least significant first, to user address
   dst. */
static word put_octets(struct proc *p, word dst, word v, word n) {
    tryte o[4];
    for (word i = 0; i < n; i++) {
        o[i] = (tryte)(v % 256);
        v = v / 256;
    }
    if (copyout(p->space, dst, o, n) < 0)
        return -EFAULT;
    return 0;
}

/* The value of n octets at o, least significant first. */
static word octets(tryte *o, word n) {
    word v = 0;
    for (word i = n - 1; i >= 0; i--)
        v = v * 256 + (word)o[i];
    return v;
}

static word get_termios(struct proc *p, word arg) {
    tryte t[TERMIOS_SIZE];
    word flags[4];
    flags[0] = iflag;
    flags[1] = oflag;
    flags[2] = cflag;
    flags[3] = lflag;
    for (word f = 0; f < 4; f++) {
        word v = flags[f];
        for (word i = 0; i < 4; i++) {
            t[4 * f + i] = (tryte)(v % 256);
            v = v / 256;
        }
    }
    t[16] = 0;
    for (word i = 0; i < NCCS; i++)
        t[17 + i] = (tryte)cc[i];
    if (copyout(p->space, arg, t, TERMIOS_SIZE) < 0)
        return -EFAULT;
    return 0;
}

static word set_termios(struct proc *p, word arg, word flush) {
    tryte t[TERMIOS_SIZE];
    if (copyin(p->space, t, arg, TERMIOS_SIZE) < 0)
        return -EFAULT;
    for (word i = 0; i < TERMIOS_SIZE; i++)
        if (t[i] < 0 || t[i] > 255)
            return -EINVAL;
    iflag = octets(t, 4);
    oflag = octets(t + 4, 4);
    cflag = octets(t + 8, 4);
    lflag = octets(t + 12, 4);
    for (word i = 0; i < NCCS; i++)
        cc[i] = (word)t[17 + i];
    decode_flags();
    if (flush)
        flush_input();
    else if (!canonical)
        w = e;                  /* a line being typed becomes readable */
    wakeup(&r);
    return 0;
}

/* ioctl on the console:
   - TCGETS writes the struct termios of 36 octets at arg; TCSETS and
     TCSETSW set it, and TCSETSF also drops unread input (ADR-0047);
   - TCFLSH with arg 0 or 2 drops unread input;
   - TIOCGPGRP writes the foreground group, and TIOCSPGRP sets it to one of
     the caller's session, an int of 4 octets at arg (ADR-0045);
   - TIOCSCTTY makes it the terminal of the session that the caller leads,
     TIOCNOTTY gives it up, and TIOCGSID writes the session (ADR-0088);
   - TIOCGWINSZ writes a struct winsize of 8 octets, four unsigned shorts:
     rows, columns, and two pixel sizes, 0; TIOCSWINSZ sets the rows and
     columns until the host's terminal changes size (ADR-0046). */
word consoleioctl(word request, word arg) {
    struct proc *p = myproc();
    tryte o[4];
    if (request == TCGETS)
        return get_termios(p, arg);
    /* What changes the terminal is for the foreground, as writing to it. */
    if (request == TCSETS || request == TCSETSW || request == TCSETSF || request == TCFLSH
        || request == TIOCSPGRP) {
        word may = may_use(p, SIGTTOU);
        if (may < 0)
            return may;
    }
    if (request == TIOCSCTTY) {
        if (session == p->sid)
            return 0;
        if (session != 0 || p->sid != p->pid)
            return -EPERM;
        session = p->sid;
        foreground = p->pgid;
        return 0;
    }
    if (request == TIOCNOTTY || request == TIOCGPGRP || request == TIOCSPGRP
        || request == TIOCGSID) {
        if (session == 0 || session != p->sid)
            return -ENOTTY;
    }
    if (request == TIOCNOTTY) {
        if (p->sid != p->pid)
            return -EPERM;
        console_hangup(p->sid);
        return 0;
    }
    if (request == TIOCGSID)
        return put_octets(p, arg, session, 4);
    if (request == TCSETS || request == TCSETSW)
        return set_termios(p, arg, 0);
    if (request == TCSETSF)
        return set_termios(p, arg, 1);
    if (request == TCFLSH) {
        if (arg < 0 || arg > 2)
            return -EINVAL;
        if (arg != 1)
            flush_input();
        return 0;
    }
    if (request == TIOCGWINSZ) {
        if (put_octets(p, arg, rows, 2) < 0 || put_octets(p, arg + 2, columns, 2) < 0 ||
            put_octets(p, arg + 4, 0, 4) < 0)
            return -EFAULT;
        return 0;
    }
    if (request == TIOCSWINSZ) {
        if (copyin(p->space, o, arg, 4) < 0)
            return -EFAULT;
        word nr = octets(o, 2);
        word nc = octets(o + 2, 2);
        if (nr != rows || nc != columns) {
            rows = nr;
            columns = nc;
            if (foreground > 0)
                signal_group(foreground, SIGWINCH);
        }
        return 0;
    }
    if (request == TIOCGPGRP)
        return put_octets(p, arg, foreground, 4);
    if (request == TIOCSPGRP) {
        if (copyin(p->space, o, arg, 4) < 0)
            return -EFAULT;
        word v = octets(o, 4);
        if (v <= 0 || v >= (word)2147483648)
            return -EINVAL;
        if (!group_in(v, session))
            return -EPERM;
        foreground = v;
        return 0;
    }
    return -ENOTTY;
}
