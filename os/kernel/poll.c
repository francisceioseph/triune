/* poll.c: ppoll, which waits until one of several files can be read
   (ADR-0055). A program that draws on the screen waits so for a key and
   for the mouse at once.

   A poller sleeps on one channel, which every device interrupt and every
   tick of the timer wake: it then looks at its files again. A pipe that
   gets data is seen at the next tick; a terminal wakes it at once. */
#include "kernel.h"

#define POLLIN 1
#define POLLOUT 4
#define POLLHUP 16
#define POLLNVAL 32
#define NPOLL NOFILE

static word poll_chan;

void pollwake(void) {
    wakeup(&poll_chan);
}

/* The signed little-endian number in the n octets at src. */
static word octets_value(const tryte *src, word n) {
    word v = 0;
    for (word i = n - 1; i >= 0; i--) {
        word o = (word)src[i];
        if (i == n - 1 && o > 127)
            o = o - 256;
        v = v * 256 + o;
    }
    return v;
}

/* What can be done now with descriptor fd, among the events asked. */
static word ready(word fd, word asked) {
    if (fd < 0 || fd >= NOFILE || myproc()->ofile[fd] == NULL)
        return POLLNVAL;
    struct file *f = myproc()->ofile[fd];
    word in = 1, out = 1, over = 0;
    if (f->type == FD_PIPE)
        in = pipe_readable(f->pipe);
    else if (f->tty != NULL && f->master) {
        in = pty_readable(f->tty);
        out = pty_writable(f->tty);
        over = pty_over(f->tty);
    } else if (f->tty != NULL)
        in = tty_readable(f->tty);
    else if (f->type == FD_DEVICE && f->ip->major == POINTER_MAJOR)
        in = pointer_readable();
    word got = 0;
    if (in && f->readable && asked % 2 == 1)
        got = POLLIN;
    if (out && f->writable && asked / 4 % 2 == 1)
        got = got + POLLOUT;
    if (over)
        got = got + POLLHUP;      /* asked or not */
    return got;
}

/* ppoll(fds, nfds, timeout, sigmask): waits until a descriptor of fds is
   ready for what its events ask (POLLIN, POLLOUT), until the timespec at
   timeout passes, or, with a null timeout, for ever. Each struct pollfd
   is 8 octets, as Linux has it: fd, events and revents. Returns how many
   are ready, 0 at the timeout, or −errno. The signal mask is not
   supported and must be null. */
word sys_ppoll(void) {
    word fds = arg(0);
    word n = arg(1);
    if (n < 0 || n > NPOLL || arg(3) != 0)
        return -EINVAL;
    word deadline = -1;
    if (arg(2) != 0) {
        word ticks;
        word r = timespec_ticks(arg(2), &ticks);
        if (r < 0)
            return r;
        deadline = start_again(myproc(), sbi_time() + ticks);
    }
    struct proc *p = myproc();
    tryte rec[8 * NPOLL];
    if (copyin(p->space, rec, fds, 8 * n) < 0)
        return -EFAULT;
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
            if (copyout(p->space, fds, rec, 8 * n) < 0)
                return -EFAULT;
            return count;
        }
        if (interrupted(p))
            return -ERESTARTNOHAND;
        sleep(&poll_chan);
    }
}
