/* poll.c: ppoll, which waits until one of several files can be read
   (ADR-0055). A program that draws on the screen waits so for a key and
   for the mouse at once.

   A poller sleeps on one channel, which every device interrupt and every
   tick of the timer wake, and so does a pipe or a terminal that has something
   new: it then looks at its files again. */
#include "kernel.h"

#define POLLIN 1
#define POLLOUT 4
#define POLLERR 8
#define POLLHUP 16
#define POLLNVAL 32
#define POLLRDNORM 64             /* as POLLIN, and as POLLOUT: no file has */
#define POLLWRNORM 256            /* more than one kind of data */
#define NPOLL 64

static word poll_chan;

void pollwake(void) {
    wakeup(&poll_chan);
}

/* The signed little-endian number in the n octets at src. */
word octets_value(const tryte *src, word n) {
    word v = 0;
    for (word i = n - 1; i >= 0; i--) {
        word o = (word)src[i];
        if (i == n - 1 && o > 127)
            o = o - 256;
        v = v * 256 + o;
    }
    return v;
}

/* The bits of asked in a + b, two different powers of two. */
static word bits_of(word asked, word a, word b) {
    return asked / a % 2 * a + asked / b % 2 * b;
}

/* What can be done now with descriptor fd, among the events asked, and what is
   wrong with it, asked or not. One that is negative is passed over. */
static word ready(word fd, word asked) {
    if (fd < 0)
        return 0;
    if (fd >= NOFILE || myproc()->ofile[fd] == NULL)
        return POLLNVAL;
    if (asked < 0)
        asked = asked + 65536;
    struct file *f = myproc()->ofile[fd];
    word in = 1, out = 1, got = 0;
    if (taken_away(f)) {
        in = out = 0;
        got = POLLHUP;
    } else if (f->type == FD_PIPE) {
        in = pipe_readable(f->pipe);
        out = pipe_writable(f->pipe);
        if (pipe_over(f->pipe))
            got = f->readable ? (word)POLLHUP : (word)POLLERR;
    } else if (f->type == FD_SOCKET) {
        in = socket_readable(f->socket);
        out = socket_writable(f->socket);
        if (socket_over(f->socket))
            got = POLLHUP;
    } else if (f->tty != NULL && f->master) {
        in = pty_readable(f->tty);
        out = pty_writable(f->tty);
        if (pty_over(f->tty))
            got = POLLHUP;
    } else if (f->tty != NULL) {
        in = tty_readable(f->tty);
        out = tty_writable(f->tty);
    } else if (f->type == FD_DEVICE && f->ip->major == POINTER_MAJOR)
        in = pointer_readable();
    else if (f->trace != NULL)
        in = trace_readable(f->trace);
    if (in && f->readable)
        got = got + bits_of(asked, POLLIN, POLLRDNORM);
    if (out && f->writable && got / POLLHUP % 2 == 0)
        got = got + bits_of(asked, POLLOUT, POLLWRNORM);
    return got;
}

/* ppoll(fds, nfds, timeout, sigmask, size): waits until a descriptor of fds is
   ready for what its events ask (POLLIN, POLLOUT), until the timespec at
   timeout passes, or, with a null timeout, for ever. Each struct pollfd
   is 8 octets, as Linux has it: fd, events and revents. Returns how many
   are ready, 0 at the timeout, or −errno. Meanwhile the signals of sigmask are
   blocked, instead of those of the process, unless it is null. */
word sys_ppoll(void) {
    word fds = arg(0);
    word n = arg(1);
    if (n < 0 || n > NPOLL)
        return -EINVAL;
    struct proc *p = myproc();
    tryte rec[8 * NPOLL];
    if (copyin(p->space, rec, fds, 8 * n) < 0)
        return -EFAULT;
    word ticks = -1;
    if (arg(2) != 0) {
        word r = timespec_ticks(arg(2), &ticks, 0);
        if (r < 0)
            return r;
    }
    if (arg(3) != 0) {
        word r = signal_suspend(arg(3), arg(4));
        if (r < 0)
            return r;
    }
    word deadline = ticks < 0 ? -1 : start_again(sbi_time() + ticks);
    for (;;) {
        word count = 0;
        for (word i = 0; i < n; i++) {
            word got = ready(octets_value(rec + 8 * i, 4), octets_value(rec + 8 * i + 4, 2));
            rec[8 * i + 6] = (tryte)(got % 256);
            rec[8 * i + 7] = (tryte)(got / 256);
            if (got != 0)
                count++;
        }
        if (count > 0 || (deadline >= 0 && sbi_time() >= deadline)) {
            /* A signal that only sigmask lets through acts before the call returns, and
               signal_deliver puts the mask back. */
            if (!interrupted())
                signal_resume();
            if (copyout(p->space, fds, rec, 8 * n) < 0)
                return -EFAULT;
            return count;
        }
        if (interrupted())
            return -ERESTARTNOHAND;   /* the mask goes back in signal_deliver */
        sleep(&poll_chan);
    }
}
