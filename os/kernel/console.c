/* console.c: the console driver and its line discipline.

   Input arrives by interrupt (source 1, spec §9.8) into a buffer. The
   driver handles backspace (8 or 127), Ctrl-U (21) and Ctrl-D (4), and
   makes a line readable when it ends. When the buffer is full, or the
   host's input has ended, it disables the source, so that a pending source
   cannot interrupt forever. Output goes straight to TX. The size of the
   terminal comes from ROWS and COLUMNS, read again at each timer tick.

   Input is echoed when a program waits for it. What is typed ahead, while
   no program reads, is echoed when it is read: so the transcript of a
   session shows each command after the prompt that reads it. */
#include "kernel.h"

#define TX ((volatile word *)(word)-2187)
#define RX ((volatile word *)(word)-2184)
#define ROWS ((volatile word *)(word)-2181)
#define COLUMNS ((volatile word *)(word)-2178)
#define PENDING ((volatile word *)(word)-8748)
#define ENABLE ((volatile word *)(word)-8745)
#define SOURCE_CONSOLE 3
#define SIZE 512
#define BACKSPACE 8
#define DEL 127
#define CTRL_D 4
#define CTRL_U 21
#define CTRL_C 3
#define CTRL_BACKSLASH 28
#define TIOCGPGRP 21519           /* 0x540F */
#define TIOCSPGRP 21520           /* 0x5410 */
#define TIOCGWINSZ 21523          /* 0x5413 */
#define TIOCSWINSZ 21524          /* 0x5414 */
#define SIGWINCH 28

static char buf[SIZE];
static word r;            /* the next octet to read */
static word w;            /* the end of what can be read */
static word e;            /* the end of what has been typed */
static word ended;        /* the host's input has ended */
static word echoed;       /* the end of what has been echoed */
static word waiting;      /* a process sleeps in consoleread */
static word foreground;   /* the group that Ctrl-C signals, or 0 */
static word rows;         /* the size that TIOCGWINSZ gives */
static word columns;
static word host_rows;    /* what ROWS and COLUMNS showed last */
static word host_columns;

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
}

/* At each timer tick: when the host's terminal has changed size, takes
   the new size and sends SIGWINCH to the foreground group. */
void consoletick(void) {
    if (*ROWS == host_rows && *COLUMNS == host_columns)
        return;
    size_from_host();
    if (foreground > 0)
        signal_group(foreground, SIGWINCH);
}

static void echo(word c) {
    if (c == BACKSPACE || c == DEL) {
        kputc(BACKSPACE);
        kputc(' ');
        kputc(BACKSPACE);
    } else if (c != CTRL_D) {
        kputc(c);
    }
}

/* Whether source 1 is pending: trit 1 of PENDING. */
static word input_pending(void) {
    word p = *PENDING;
    if ((p >> 1) - ((p >> 2) << 1) == 1)
        return 1;
    return 0;
}

/* Takes the input that has arrived, until the buffer is full. */
void consoleintr(void) {
    while (input_pending()) {
        if (e - r >= SIZE) {
            *ENABLE = 0;        /* full: consoleread enables it again */
            return;
        }
        word c = *RX;
        *RX = 0;
        if (c == -1) {
            ended = 1;
            w = e;
            *ENABLE = 0;
            wakeup(&r);
            return;
        }
        if (c == '\r')
            c = '\n';
        if (c == BACKSPACE || c == DEL) {
            if (e != w) {
                e--;
                if (echoed > e) {
                    echoed = e;
                    echo(c);
                }
            }
        } else if (c == CTRL_C || c == CTRL_BACKSLASH) {
            /* The line typed so far is dropped, and the foreground group
               gets SIGINT or SIGQUIT (ADR-0045). */
            e = w;
            if (echoed > e)
                echoed = e;
            kputc('^');
            kputc(c == CTRL_C ? (word)'C' : (word)'\\');
            kputc('\n');
            signal_keyboard(foreground, (word)(c == CTRL_BACKSLASH));
        } else if (c == CTRL_U) {
            while (e != w && buf[(e - 1) % SIZE] != '\n') {
                e--;
                if (echoed > e) {
                    echoed = e;
                    echo(BACKSPACE);
                }
            }
        } else {
            buf[e % SIZE] = (char)(int)c;
            e++;
            if (waiting && echoed == e - 1) {
                echo(c);
                echoed = e;
            }
            if (c == '\n' || c == CTRL_D || e - r == SIZE) {
                w = e;
                wakeup(&r);
            }
        }
    }
}

/* Echoes what was typed ahead, up to the end of the line that starts at
   r, or all of it if no line is complete. */
static void echo_ahead(void) {
    if (echoed < r)
        echoed = r;
    word stop = e;
    for (word i = r; i < w; i++) {
        if (buf[i % SIZE] == '\n' || buf[i % SIZE] == CTRL_D) {
            stop = i + 1;
            break;
        }
    }
    while (echoed < stop) {
        echo((word)buf[echoed % SIZE]);
        echoed++;
    }
}

/* Reads at most n octets to user address dst, up to the end of a line.
   Returns 0 at the end of input. */
word consoleread(word dst, word n) {
    struct proc *p = myproc();
    word want = n;
    echo_ahead();
    while (n > 0) {
        while (r == w) {
            if (ended)
                return want - n;
            if (interrupted(p))
                return -EINTR;
            echo_ahead();
            waiting = 1;
            sleep(&r);
            waiting = 0;
            echo_ahead();
        }
        char c = buf[r % SIZE];
        r++;
        if (!ended)
            *ENABLE = SOURCE_CONSOLE;
        if (c == CTRL_D) {
            if (n < want)
                r--;            /* keep it: the next read returns 0 */
            break;
        }
        tryte t = (tryte)(int)c;
        if (copyout(p->root, dst, &t, 1) < 0)
            return -EFAULT;
        dst++;
        n--;
        if (c == '\n')
            break;
    }
    return want - n;
}

/* Writes n octets from user address src. */
word consolewrite(word src, word n) {
    struct proc *p = myproc();
    tryte chunk[128];
    word done = 0;
    while (done < n) {
        word m = n - done;
        if (m > 128)
            m = 128;
        if (copyin(p->root, chunk, src + done, m) < 0)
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
    if (copyout(p->root, dst, o, n) < 0)
        return -EFAULT;
    return 0;
}

/* ioctl on the console: TIOCGPGRP writes the foreground group, and
   TIOCSPGRP sets it, an int of 4 octets at arg (ADR-0045). TIOCGWINSZ
   writes a struct winsize of 8 octets, four unsigned shorts: rows,
   columns, and two pixel sizes, 0; TIOCSWINSZ sets the rows and columns
   until the host's terminal changes size (ADR-0046). */
word consoleioctl(word request, word arg) {
    struct proc *p = myproc();
    tryte o[4];
    if (request == TIOCGWINSZ) {
        if (put_octets(p, arg, rows, 2) < 0 || put_octets(p, arg + 2, columns, 2) < 0 ||
            put_octets(p, arg + 4, 0, 4) < 0)
            return -EFAULT;
        return 0;
    }
    if (request == TIOCSWINSZ) {
        if (copyin(p->root, o, arg, 4) < 0)
            return -EFAULT;
        word r = (word)o[0] + 256 * (word)o[1];
        word c = (word)o[2] + 256 * (word)o[3];
        if (r != rows || c != columns) {
            rows = r;
            columns = c;
            if (foreground > 0)
                signal_group(foreground, SIGWINCH);
        }
        return 0;
    }
    if (request == TIOCGPGRP)
        return put_octets(p, arg, foreground, 4);
    if (request == TIOCSPGRP) {
        if (copyin(p->root, o, arg, 4) < 0)
            return -EFAULT;
        word v = 0;
        for (word i = 3; i >= 0; i--)
            v = v * 256 + (word)o[i];
        if (v <= 0 || v >= (word)2147483648)
            return -EINVAL;
        foreground = v;
        return 0;
    }
    return -ENOTTY;
}
