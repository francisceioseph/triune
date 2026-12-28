/* tty.c: terminals: the line discipline, which the console and the
   pseudo-terminals share (ADR-0089).

   The line discipline follows a struct termios (ADR-0047). In canonical
   mode, the default, it handles erase (VERASE, and backspace 8), kill
   (VKILL) and end of file (VEOF), and makes a line readable when it ends.
   Otherwise each octet is readable as it arrives, and VMIN and VTIME say
   how long a read waits. With ISIG, VINTR, VQUIT and VSUSP signal the
   foreground group; with ICRNL, a carriage return arrives as a new line.

   Input is echoed, with ECHO, when a program waits for it. What is typed
   ahead, while no program reads, is echoed when it is read: so the
   transcript of a session shows each command after the prompt that reads
   it.

   A pseudo-terminal has two sides. The slave, /dev/pts/N, is a terminal as
   the console is. The master, a file that open("/dev/ptmx") gives, stands for
   the keyboard and the screen: what is written to it is typed, and what the
   slave shows is read from it. */
#include "kernel.h"

#define SIZE 512                  /* what is typed and not read yet */
#define OUT 1024                  /* what a slave shows and the master has not read */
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
#define TIOCGPTN ((word)2147767344) /* 0x80045430 */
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
#define IUTF8 16384               /* 040000 */
#define OPOST 1                   /* c_oflag */
#define ONLCR 4
#define ISIG 1                    /* c_lflag */
#define ICANON 2
#define ECHO 8
#define TOSTOP 256                /* 0400 */

struct tty {
    word r;                       /* the next octet to read */
    word w;                       /* the end of what can be read */
    word e;                       /* the end of what has been typed */
    word ended;                   /* no more will be typed */
    word echoed;                  /* the end of what has been echoed */
    word waiting;                 /* a process sleeps in tty_read */
    word session;                 /* the session whose terminal it is, or 0 (ADR-0088) */
    word foreground;              /* the group that may read, and that Ctrl-C signals, or 0 */
    word rows, columns;
    /* The termios, as TCGETS gives it, and the flags the discipline tests. */
    word iflag, oflag, cflag, lflag;
    word cc[NCCS];
    word icrnl, utf8, isig, canonical, echoing, newlines;
    char buf[SIZE];
    /* Of a pseudo-terminal: the files open on each side, whether the slave was
       ever open, who made it, and what the slave shows, from or to ow. */
    word masters, slaves, used, owner;
    word or, ow;
    char out[OUT];
};

static struct tty console;
/* The pseudo-terminals, a page each while a side of it is open, or NULL. */
static struct tty *ptys[NPTY];

/* Whether bit b, a power of two, is set in the flags v. */
static word has(word v, word b) {
    return (v / b) % 2;
}

static void decode_flags(struct tty *t) {
    t->icrnl = has(t->iflag, ICRNL);
    t->utf8 = has(t->iflag, IUTF8);
    t->isig = has(t->lflag, ISIG);
    t->canonical = has(t->lflag, ICANON);
    t->echoing = has(t->lflag, ECHO);
    t->newlines = (word)(has(t->oflag, OPOST) && has(t->oflag, ONLCR));
}

static void set_up(struct tty *t) {
    memset_t((__tryte *)t, 0, sizeof(struct tty));
    t->rows = 24;
    t->columns = 80;
    /* Linux's defaults: ICRNL|IXON|IUTF8; OPOST|ONLCR; CS8|CREAD|B38400;
       ISIG|ICANON|ECHO|ECHOE|ECHOK|IEXTEN. */
    t->iflag = 17664;
    t->oflag = 5;
    t->cflag = 191;
    t->lflag = 32827;
    t->cc[VINTR] = 3;
    t->cc[VQUIT] = 28;
    t->cc[VERASE] = 127;
    t->cc[VKILL] = 21;
    t->cc[VEOF] = 4;
    t->cc[VMIN] = 1;
    t->cc[VSUSP] = 26;
    decode_flags(t);
}

struct tty *tty_console(void) {
    return &console;
}

void ttyinit(void) {
    set_up(&console);
}

/* Terminal i of 0 … NPTY, the console being the last; NULL if there is none. */
static struct tty *tty_at(word i) {
    return i == NPTY ? &console : ptys[i];
}

/* The number of the terminal of session sid: that of its slave, NPTY for the
   console, or −1 if the session has none. */
word tty_number(word sid) {
    for (word i = 0; i <= NPTY; i++) {
        struct tty *t = tty_at(i);
        if (t != NULL && t->session == sid)
            return i;
    }
    return -1;
}

/* The terminal of session sid, or NULL. */
static struct tty *tty_of(word sid) {
    word i = tty_number(sid);
    return i < 0 ? NULL : tty_at(i);
}

/* Whether the slave can show c without losing any of it: a new line takes two
   octets. The host takes all that the console shows. */
static word room(struct tty *t) {
    return (word)(t == &console || t->ow - t->or <= OUT - 2);
}

/* Shows c. The host's terminal starts a new line by itself; for a master the
   discipline does it, with OPOST and ONLCR. An echo that has no room is
   lost. */
static void put(struct tty *t, word c) {
    if (t == &console) {
        kputc(c);
        return;
    }
    if (!room(t))
        return;
    word first = (word)(t->ow == t->or);    /* only then may someone wait */
    if (c == '\n' && t->newlines) {
        t->out[t->ow % OUT] = '\r';
        t->ow++;
    }
    t->out[t->ow % OUT] = (char)(int)c;
    t->ow++;
    if (first) {
        wakeup(&t->or);
        pollwake();
    }
}

/* There is room for more input. */
static void more(struct tty *t) {
    if (t == &console) {
        if (!t->ended)
            source_enable(SOURCE_CONSOLE, 1);
        return;
    }
    if (t->e - t->r < SIZE - 1 && t->e != t->r)
        return;                   /* it was not full, so no one waits */
    wakeup(&t->masters);
    pollwake();
}

/* Whether c ends input in canonical mode. */
static word is_eof(struct tty *t, word c) {
    return (word)(t->canonical && c == t->cc[VEOF] && c != 0);
}

static void echo(struct tty *t, word c) {
    if (t->echoing && !is_eof(t, c))
        put(t, c);
}

/* How many columns character c takes, near enough to put the cursor right for
   what is typed: 0 for a mark over the letter before it, and 2 for the scripts of
   East Asia and most pictures. The library has the whole table (ADR-0096). */
static word width(word c) {
    if (c >= 768 && c < 880)                            /* 0300 to 036F */
        return 0;
    if (c < 4352)                                       /* 1100 */
        return 1;
    return (word)(c < 4448                              /* 1100 to 115F */
                  || (c >= 11904 && c < 42192 && c != 12351)   /* 2E80 to A4CF */
                  || (c >= 44032 && c < 55204)          /* AC00 to D7A3 */
                  || (c >= 63744 && c < 64256)          /* F900 to FAFF */
                  || (c >= 65280 && c < 65377)          /* FF00 to FF60 */
                  || (c >= 127744 && c < 129536)        /* 1F300 to 1F9FF */
                  || c >= 131072) + 1;                  /* 20000 */
}

/* Takes away the last character of what was typed, which is one octet unless
   the terminal has IUTF8, and what shows of it. */
static void erase(struct tty *t) {
    word c = 0;
    word scale = 1;
    word n = 0;
    word o;
    do {
        n++;
        o = (word)t->buf[(t->e - n) % SIZE];
        if (o < 128 || o >= 192)
            break;
        c += (o - 128) * scale;
        scale *= 64;
    } while (n < 4 && t->utf8 && t->e - n != t->w);
    word all = o >= 240 ? 4 : o >= 224 ? 3 : o >= 192 ? 2 : 1;
    if (t->utf8 && all == n && n > 1) {
        c += (o - (all == 4 ? 240 : all == 3 ? 224 : 192)) * scale;
    } else {
        n = 1;                                          /* of no character */
        c = 0;
    }
    t->e -= n;
    if (t->echoed <= t->e)
        return;
    t->echoed = t->e;
    for (word i = width(c); i > 0 && t->echoing; i--) {
        put(t, BACKSPACE);
        put(t, ' ');
        put(t, BACKSPACE);
    }
}

/* Whether a read would not wait: input to read, or its end. In
   canonical mode, input becomes readable a line at a time. */
word tty_readable(struct tty *t) {
    return t->r != t->w || t->ended;
}

/* Whether a write to the slave would not wait. */
word tty_writable(struct tty *t) {
    return (word)(room(t) || t->masters == 0);
}

/* The signal that octet c sends, or 0. */
static word key_signal(struct tty *t, word c) {
    if (!t->isig || c == 0)
        return 0;
    return c == t->cc[VINTR] ? (word)SIGINT : c == t->cc[VQUIT] ? (word)SIGQUIT
           : c == t->cc[VSUSP] ? (word)SIGTSTP : 0;
}

/* Whether p may use the terminal now, as only the foreground group of its
   session may. If it may not, its group gets the signal s, SIGTTIN or SIGTTOU,
   which stops it: returns −ERESTART. One that refuses SIGTTIN, or whose group
   nobody would continue, gets −EIO; one that refuses SIGTTOU may. */
static word may_use(struct tty *t, struct proc *p, word s) {
    if (t->session == 0 || p->sid != t->session || t->foreground == 0 || p->pgid == t->foreground)
        return 0;
    if (signal_refused(s))
        return s == SIGTTOU ? 0 : -EIO;
    if (orphaned(p->pgid, p->sid))
        return -EIO;
    signal_group(p->pgid, s);
    return -ERESTART;
}

/* Gives the terminal a size; if it is another, the foreground group gets
   SIGWINCH. */
void tty_resize(struct tty *t, word rows, word columns) {
    if (rows == t->rows && columns == t->columns)
        return;
    t->rows = rows;
    t->columns = columns;
    if (t->foreground > 0)
        signal_group(t->foreground, SIGWINCH);
}

/* At each timer tick: wakes the readers that wait with a timeout. */
void tty_tick(void) {
    for (word i = 0; i <= NPTY; i++) {
        struct tty *t = tty_at(i);
        if (t != NULL && t->waiting)
            wakeup(&t->r);
    }
}

/* Those who wait for what is typed at the console look again. */
void tty_wake_readers(void) {
    wakeup(&console.r);
    pollwake();
}

/* Drops the input that has not been read. */
static void flush_input(struct tty *t) {
    t->r = t->e;
    t->w = t->e;
    t->echoed = t->e;
    more(t);
}

/* The terminal is of no session any more: the foreground group hears of it. */
static void let_go(struct tty *t) {
    word group = t->foreground;
    t->session = 0;
    t->foreground = 0;
    if (group > 0) {
        signal_group(group, SIGHUP);
        signal_group(group, SIGCONT);
    }
}

/* The leader of session sid ended, or gives its terminal up. */
void tty_hangup(word sid) {
    struct tty *t = tty_of(sid);
    if (t != NULL)
        let_go(t);
}

/* Whether what has been typed fills the buffer. */
word tty_full(struct tty *t) {
    return (word)(t->e - t->r >= SIZE);
}

/* No more will be typed. */
void tty_end(struct tty *t) {
    t->ended = 1;
    t->w = t->e;
    wakeup(&t->r);
    pollwake();
}

/* Takes octet c, which was typed; the buffer MUST NOT be full. */
void tty_input(struct tty *t, word c) {
    if (c == '\r' && t->icrnl)
        c = '\n';
    word s = key_signal(t, c);
    if (s != 0) {
        /* The line typed so far is dropped, and the foreground group
           gets SIGINT, SIGQUIT or SIGTSTP (ADR-0045). */
        t->e = t->w;
        if (t->echoed > t->e)
            t->echoed = t->e;
        if (t->echoing) {
            put(t, '^');
            put(t, s == SIGINT ? (word)'C' : s == SIGQUIT ? (word)'\\' : (word)'Z');
            put(t, '\n');
        }
        if (t->foreground > 0)
            signal_group(t->foreground, s);
    } else if (t->canonical && (c == BACKSPACE || (c != 0 && c == t->cc[VERASE]))) {
        if (t->e != t->w)
            erase(t);
    } else if (t->canonical && c != 0 && c == t->cc[VKILL]) {
        while (t->e != t->w && t->buf[(t->e - 1) % SIZE] != '\n')
            erase(t);
    } else {
        t->buf[t->e % SIZE] = (char)(int)c;
        t->e++;
        if (t->waiting && t->echoed == t->e - 1) {
            echo(t, c);
            t->echoed = t->e;
        }
        if (!t->canonical || c == '\n' || is_eof(t, c) || t->e - t->r == SIZE) {
            t->w = t->e;
            wakeup(&t->r);
        }
    }
}

/* Takes the next readable octet to user address dst. */
static word take(struct tty *t, struct proc *p, word dst) {
    tryte c = (tryte)(int)t->buf[t->r % SIZE];
    t->r++;
    more(t);
    if (copyout(p->space, dst, &c, 1) < 0)
        return -EFAULT;
    return 0;
}

/* Echoes what was typed ahead, up to the end of the line that starts at
   r, or all of it if no line is complete. Without ECHO, it echoes
   nothing and keeps the rest to echo when it is read. */
static void echo_ahead(struct tty *t) {
    if (t->echoed < t->r)
        t->echoed = t->r;
    if (!t->echoing)
        return;                 /* echoed when read, if echo comes back */
    word stop = t->e;
    for (word i = t->r; i < t->w; i++) {
        if (t->buf[i % SIZE] == '\n' || is_eof(t, (word)t->buf[i % SIZE])) {
            stop = i + 1;
            break;
        }
    }
    while (t->echoed < stop) {
        echo(t, (word)t->buf[t->echoed % SIZE]);
        t->echoed++;
    }
}

/* The ticks of VTIME, in tenths of a second. */
static word vtime_ticks(struct tty *t) {
    return t->cc[VTIME] * (clock_frequency() / 10);
}

/* Reads in noncanonical mode, as VMIN and VTIME say (ADR-0047):
   - VMIN 0, VTIME 0: what has arrived, perhaps nothing;
   - VMIN 0, VTIME t: waits up to t tenths of a second for one octet;
   - VMIN m, VTIME 0: waits for m octets, or n if fewer;
   - VMIN m, VTIME t: waits for one octet, then for m, or until t tenths
     pass with nothing new. */
static word read_raw(struct tty *t, struct proc *p, word dst, word n, word nonblock) {
    word vmin = t->cc[VMIN];
    word vtime = t->cc[VTIME];
    word need = vmin;
    if (need > n)
        need = n;
    word deadline = 0;
    if (vtime > 0 && vmin == 0)
        deadline = sbi_time() + vtime_ticks(t);
    word got = 0;
    echo_ahead(t);
    while (got < n) {
        if (t->r == t->w) {
            if (t->ended || (vmin == 0 && (vtime == 0 || got > 0)))
                break;
            if (vmin > 0 && got >= need)
                break;
            if (deadline != 0 && sbi_time() >= deadline)
                break;
            if (interrupted()) {
                if (got > 0)
                    break;
                return -ERESTART;
            }
            if (nonblock)
                return got > 0 ? got : -EAGAIN;
            echo_ahead(t);
            t->waiting = 1;
            word era = console_era;
            sleep(&t->r);
            t->waiting = 0;
            if (era != console_era && t == &console)
                return -EIO;      /* this and what is typed now is for others */
            echo_ahead(t);
            continue;
        }
        if (take(t, p, dst) < 0)
            return got > 0 ? got : -EFAULT;
        dst++;
        got++;
        if (vmin > 0 && vtime > 0)
            deadline = sbi_time() + vtime_ticks(t);
    }
    return got;
}

/* Reads at most n octets to user address dst: in canonical mode, up to
   the end of a line. Returns 0 at the end of input. */
word tty_read(struct tty *t, word dst, word n, word nonblock) {
    struct proc *p = myproc();
    word may = may_use(t, p, SIGTTIN);
    if (may < 0)
        return may;
    if (!t->canonical)
        return read_raw(t, p, dst, n, nonblock);
    word want = n;
    echo_ahead(t);
    while (n > 0) {
        while (t->r == t->w) {
            if (t->ended)
                return want - n;
            if (interrupted())
                return want > n ? want - n : -ERESTART;
            if (nonblock)
                return want > n ? want - n : -EAGAIN;
            echo_ahead(t);
            t->waiting = 1;
            word era = console_era;
            sleep(&t->r);
            t->waiting = 0;
            if (era != console_era && t == &console)
                return -EIO;      /* this and what is typed now is for others */
            echo_ahead(t);
            if (!t->canonical)
                return want - n;
        }
        word c = (word)t->buf[t->r % SIZE];
        if (is_eof(t, c)) {
            if (n == want)
                t->r++;            /* else keep it: the next read returns 0 */
            more(t);
            break;
        }
        if (take(t, p, dst) < 0)
            return -EFAULT;
        dst++;
        n--;
        if (c == '\n')
            break;
    }
    return want - n;
}

/* Writes n octets from user address src. OPOST and ONLCR act for a
   pseudo-terminal only: the host's terminal starts a new line on a new line.
   A slave without a master gives EIO. */
word tty_write(struct tty *t, word src, word n, word nonblock) {
    struct proc *p = myproc();
    word may = has(t->lflag, TOSTOP) ? may_use(t, p, SIGTTOU) : 0;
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
            while (t != &console && (t->masters == 0 || !room(t))) {
                if (t->masters == 0)
                    return done > 0 ? done : -EIO;
                if (interrupted())
                    return done > 0 ? done : -ERESTART;
                if (nonblock)
                    return done > 0 ? done : -EAGAIN;
                sleep(&t->ow);
            }
            put(t, (word)chunk[i]);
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

static word get_termios(struct tty *t, struct proc *p, word arg) {
    tryte m[TERMIOS_SIZE];
    word flags[4];
    flags[0] = t->iflag;
    flags[1] = t->oflag;
    flags[2] = t->cflag;
    flags[3] = t->lflag;
    for (word f = 0; f < 4; f++) {
        word v = flags[f];
        for (word i = 0; i < 4; i++) {
            m[4 * f + i] = (tryte)(v % 256);
            v = v / 256;
        }
    }
    m[16] = 0;
    for (word i = 0; i < NCCS; i++)
        m[17 + i] = (tryte)t->cc[i];
    if (copyout(p->space, arg, m, TERMIOS_SIZE) < 0)
        return -EFAULT;
    return 0;
}

static word set_termios(struct tty *t, struct proc *p, word arg, word flush) {
    tryte m[TERMIOS_SIZE];
    if (copyin(p->space, m, arg, TERMIOS_SIZE) < 0)
        return -EFAULT;
    for (word i = 0; i < TERMIOS_SIZE; i++)
        if (m[i] < 0 || m[i] > 255)
            return -EINVAL;
    t->iflag = octets(m, 4);
    t->oflag = octets(m + 4, 4);
    t->cflag = octets(m + 8, 4);
    t->lflag = octets(m + 12, 4);
    for (word i = 0; i < NCCS; i++)
        t->cc[i] = (word)m[17 + i];
    decode_flags(t);
    if (flush)
        flush_input(t);
    else if (!t->canonical)
        t->w = t->e;                  /* a line being typed becomes readable */
    wakeup(&t->r);
    return 0;
}

/* TIOCGWINSZ and TIOCSWINSZ, on either side. */
static word size_ioctl(struct tty *t, word request, word arg) {
    struct proc *p = myproc();
    tryte o[4];
    if (request == TIOCGWINSZ) {
        if (put_octets(p, arg, t->rows, 2) < 0 || put_octets(p, arg + 2, t->columns, 2) < 0 ||
            put_octets(p, arg + 4, 0, 4) < 0)
            return -EFAULT;
        return 0;
    }
    if (request == TIOCSWINSZ) {
        if (copyin(p->space, o, arg, 4) < 0)
            return -EFAULT;
        word nr = octets(o, 2);
        word nc = octets(o + 2, 2);
        tty_resize(t, nr, nc);
        return 0;
    }
    return -ENOTTY;
}

/* ioctl on a terminal:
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
word tty_ioctl(struct tty *t, word request, word arg) {
    struct proc *p = myproc();
    if (request == TCGETS)
        return get_termios(t, p, arg);
    /* What changes the terminal is for the foreground, as writing to it. */
    if (request == TCSETS || request == TCSETSW || request == TCSETSF || request == TCFLSH
        || request == TIOCSPGRP) {
        word may = may_use(t, p, SIGTTOU);
        if (may < 0)
            return may;
    }
    if (request == TIOCSCTTY) {
        if (t->session == p->sid)
            return 0;
        if (t->session != 0 || p->sid != p->pid || tty_of(p->sid) != NULL)
            return -EPERM;
        t->session = p->sid;
        t->foreground = p->pgid;
        return 0;
    }
    if (request == TIOCNOTTY || request == TIOCGPGRP || request == TIOCSPGRP
        || request == TIOCGSID) {
        if (t->session == 0 || t->session != p->sid)
            return -ENOTTY;
    }
    if (request == TIOCNOTTY) {
        if (p->sid != p->pid)
            return -EPERM;
        tty_hangup(p->sid);
        return 0;
    }
    if (request == TIOCGSID)
        return put_octets(p, arg, t->session, 4);
    if (request == TCSETS || request == TCSETSW)
        return set_termios(t, p, arg, 0);
    if (request == TCSETSF)
        return set_termios(t, p, arg, 1);
    if (request == TCFLSH) {
        if (arg < 0 || arg > 2)
            return -EINVAL;
        if (arg != 1)
            flush_input(t);
        return 0;
    }
    if (request == TIOCGPGRP)
        return put_octets(p, arg, t->foreground, 4);
    if (request == TIOCSPGRP) {
        tryte o[4];
        if (copyin(p->space, o, arg, 4) < 0)
            return -EFAULT;
        word v = octets(o, 4);
        if (v <= 0 || v >= (word)2147483648)
            return -EINVAL;
        if (!group_in(v, t->session))
            return -EPERM;
        t->foreground = v;
        return 0;
    }
    return size_ioctl(t, request, arg);
}

/* The controlling terminal of a session's leader that has none: what it opens
   first, unless it says O_NOCTTY. */
void tty_opened(struct tty *t, word noctty) {
    struct proc *p = myproc();
    if (t != &console) {
        t->slaves++;
        t->used = 1;
    }
    if (!noctty && p->sid == p->pid && t->session == 0 && tty_of(p->sid) == NULL) {
        t->session = p->sid;
        t->foreground = p->pgid;
    }
}

/* The terminal of the caller's session, which /dev/tty is, or NULL. */
struct tty *tty_mine(void) {
    return tty_of(myproc()->sid);
}

/* Slave n, if its master is open and the caller may use it: who made it, or
   root. Else NULL, and *err. */
struct tty *pty_slave(word n, word *err) {
    struct tty *t = n >= 0 && n < NPTY ? ptys[n] : NULL;
    if (t == NULL || t->masters == 0) {
        *err = -EIO;
        return NULL;
    }
    word user = myproc()->euid;
    if (user != 0 && user != t->owner) {
        *err = -EACCES;
        return NULL;
    }
    return t;
}

/* A new pseudo-terminal, whose master the caller opens. */
struct tty *pty_new(word *err) {
    for (word i = 0; i < NPTY; i++) {
        if (ptys[i] != NULL)
            continue;
        struct tty *t = (struct tty *)kalloc();
        if (t == NULL) {
            *err = -ENOMEM;
            return NULL;
        }
        set_up(t);
        t->masters = 1;
        t->owner = myproc()->euid;
        ptys[i] = t;
        return t;
    }
    *err = -ENOSPC;
    return NULL;
}

/* The last descriptor of a file on t closed. Without its master a slave has no
   input any more and nowhere to write, and its session hears of it. */
void tty_close(struct tty *t, word master) {
    if (t == &console)
        return;
    if (master) {
        t->masters--;
        word sid = t->session;
        tty_end(t);
        if (sid > 0)
            signal_process(sid, SIGHUP);
        let_go(t);
        wakeup(&t->ow);
    } else {
        t->slaves--;
        wakeup(&t->or);
        pollwake();
    }
    if (t->masters > 0 || t->slaves > 0)
        return;
    for (word i = 0; i < NPTY; i++) {
        if (ptys[i] == t)
            ptys[i] = NULL;
    }
    kfree((word)t);
}

/* Whether every slave closed: the master has read all that there is. */
word pty_over(struct tty *t) {
    return (word)(t->used && t->slaves == 0);
}

/* Whether a read of the master would not wait; and a write. */
word pty_readable(struct tty *t) {
    return (word)(t->ow > t->or || pty_over(t));
}

word pty_writable(struct tty *t) {
    return (word)!tty_full(t);
}

/* Reads what the slave shows: what there is, at most n octets. EIO once every
   slave has closed, as in Linux. */
word pty_read(struct tty *t, word dst, word n, word nonblock) {
    struct proc *p = myproc();
    if (n == 0)
        return 0;
    while (t->ow == t->or) {
        if (pty_over(t))
            return -EIO;
        if (interrupted())
            return -ERESTART;
        if (nonblock)
            return -EAGAIN;
        sleep(&t->or);
    }
    word done = 0;
    while (done < n && t->or < t->ow) {
        tryte chunk[128];
        word m = 0;
        while (m < 128 && m < n - done && t->or + m < t->ow) {
            chunk[m] = (tryte)(int)t->out[(t->or + m) % OUT];
            m++;
        }
        if (copyout(p->space, dst + done, chunk, m) < 0)
            return done > 0 ? done : -EFAULT;
        t->or = t->or + m;
        done = done + m;
    }
    wakeup(&t->ow);
    pollwake();
    return done;
}

/* Types n octets: as many as there is room for, and waits only for the
   first. One that sends a signal needs no room, or a program that reads nothing
   could not be stopped. */
word pty_write(struct tty *t, word src, word n, word nonblock) {
    struct proc *p = myproc();
    word done = 0;
    while (done < n) {
        tryte c;
        if (copyin(p->space, &c, src + done, 1) < 0)
            return done > 0 ? done : -EFAULT;
        if (c < 0 || c > 255)
            return done > 0 ? done : -EINVAL;
        while (tty_full(t) && key_signal(t, (word)c) == 0) {
            if (done > 0)
                return done;
            if (interrupted())
                return -ERESTART;
            if (nonblock)
                return -EAGAIN;
            sleep(&t->masters);
        }
        tty_input(t, (word)c);
        done++;
    }
    pollwake();
    return done;
}

/* ioctl on a master: TIOCGPTN writes the number of the slave; the modes, the
   foreground group and the size are the slave's. */
word pty_ioctl(struct tty *t, word request, word arg) {
    struct proc *p = myproc();
    if (request == TIOCGPTN) {
        for (word i = 0; i < NPTY; i++) {
            if (ptys[i] == t)
                return put_octets(p, arg, i, 4);
        }
    }
    if (request == TCGETS)
        return get_termios(t, p, arg);
    if (request == TCSETS || request == TCSETSW || request == TCSETSF)
        return set_termios(t, p, arg, (word)(request == TCSETSF));
    if (request == TIOCGPGRP)
        return put_octets(p, arg, t->foreground, 4);
    return size_ioctl(t, request, arg);
}
