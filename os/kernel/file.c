/* file.c: open files. A file is a pipe, an inode, a socket, or a device; several
   descriptors, in one process or several, may share it. */
#include "net.h"

static struct file files[NFILE];

/* How often vhangup took the console, the screen and the pointer from those who had
   them (ADR-0125). A file that a process of root opened stays. */
word console_era;

/* Whether f is one that vhangup took away. */
word taken_away(struct file *f) {
    if (f->type != FD_DEVICE || f->era == -1 || f->era == console_era)
        return 0;
    return f->tty != NULL ? f->tty == tty_console()
                          : f->ip->major == SCREEN_MAJOR || f->ip->major == POINTER_MAJOR;
}

/* vhangup(): who comes next at the console is alone with it. */
word sys_vhangup(void) {
    if (myproc()->euid != 0)
        return -EPERM;
    console_era++;
    tty_wake_readers();
    pointer_wake_readers();
    return 0;
}

struct file *filealloc(void) {
    for (word i = 0; i < NFILE; i++) {
        if (files[i].ref == 0) {
            struct file *f = &files[i];
            f->ref = 1;
            f->type = FD_NONE;
            f->readable = 0;
            f->writable = 0;
            f->off = 0;
            f->append = 0;
            f->nonblock = 0;
            f->era = -1;
            f->pipe = NULL;
            f->socket = NULL;
            f->ip = NULL;
            f->tty = NULL;
            f->master = 0;
            f->trace = NULL;
            return f;
        }
    }
    return NULL;
}

struct file *filedup(struct file *f) {
    f->ref++;
    return f;
}

void fileclose(struct file *f) {
    f->ref--;
    if (f->ref > 0)
        return;
    lock_drop(f, NULL);
    if (f->type == FD_PIPE && f->ip != NULL) {
        if (pipe_leave(f->pipe, f->readable, f->writable))
            f->ip->fifo = NULL;
        iput(f->ip);
    } else if (f->type == FD_PIPE)
        pipeclose(f->pipe, f->writable);
    else if (f->type == FD_SOCKET)
        socket_close(f->socket);
    else if (f->type == FD_INODE || f->type == FD_DEVICE)
        iput(f->ip);
    if (f->tty != NULL)
        tty_close(f->tty, f->master);
    f->tty = NULL;
    if (f->trace != NULL)
        trace_close(f->trace);
    f->trace = NULL;
    f->type = FD_NONE;
}

/* Whether some descriptor can write to ip. */
word file_writing(struct inode *ip) {
    for (word i = 0; i < NFILE; i++) {
        struct file *f = &files[i];
        if (f->ref > 0 && f->type == FD_INODE && f->ip == ip && f->writable)
            return 1;
    }
    return 0;
}

/* Reads at most n octets of a file, from octet off on, to user address dst. */
word fileread_at(struct file *f, word dst, word n, word off) {
    if (f->ip->type == T_DIR)
        return -EISDIR;
    word r = readi(f->ip, 1, dst, off, n);
    if (r > 0)
        iread(f->ip);
    return r;
}

/* Reads at most n octets to user address dst. */
word fileread(struct file *f, word dst, word n) {
    if (!f->readable)
        return -EBADF;
    if (taken_away(f))
        return -EIO;
    if (f->type == FD_PIPE)
        return piperead(f->pipe, dst, n, f->nonblock);
    if (f->type == FD_SOCKET)
        return socket_receive(f->socket, dst, n, f->nonblock);
    if (f->type == FD_DEVICE) {
        if (f->tty != NULL)
            return f->master ? pty_read(f->tty, dst, n, f->nonblock)
                             : tty_read(f->tty, dst, n, f->nonblock);
        if (f->ip->major == POINTER_MAJOR)
            return pointerread(dst, n, f->nonblock);
        if (f->ip->major == PROCESSES_MAJOR)
            return proc_table(dst, n, &f->off);
        if (f->ip->major == NETWORK_MAJOR)
            return net_table(dst, n, &f->off);
        if (f->trace != NULL)
            return trace_read(f->trace, dst, n, f->nonblock);
        if (f->ip->major == NULL_MAJOR)
            return 0;
        return -EINVAL;
    }
    if (f->type == FD_INODE) {
        word r = fileread_at(f, dst, n, f->off);
        if (r > 0)
            f->off = f->off + r;
        return r;
    }
    return -EBADF;
}

/* Writes n octets from user address src to a file, from octet off on, in steps that the
   journal has room for (ADR-0084). */
word filewrite_at(struct file *f, word src, word n, word off) {
    word done = 0;
    word r;
    do {
        word m = OPDATA * PAGE - off % PAGE;
        if (m > n - done)
            m = n - done;
        r = begin_op();
        if (r == 0) {
            /* What anyone but root writes does not run as its owner. */
            written(f->ip);
            r = writei(f->ip, 1, src + done, off, m);
            end_op();
        }
        if (r > 0) {
            off = off + r;
            done = done + r;
        }
        if (r < m)
            break;
    } while (done < n);
    return done > 0 ? done : r;
}

/* Writes n octets from user address src. */
word filewrite(struct file *f, word src, word n) {
    if (!f->writable)
        return -EBADF;
    if (taken_away(f))
        return -EIO;
    if (f->type == FD_PIPE)
        return pipewrite(f->pipe, src, n, f->nonblock, 0);
    if (f->type == FD_SOCKET)
        return socket_send(f->socket, src, n, f->nonblock);
    if (f->type == FD_DEVICE) {
        if (f->tty != NULL)
            return f->master ? pty_write(f->tty, src, n, f->nonblock)
                             : tty_write(f->tty, src, n, f->nonblock);
        if (f->ip->major == SCREEN_MAJOR)
            return screenwrite(src, n);
        if (f->ip->major == NULL_MAJOR)
            return n;             /* takes everything, and does not look at it */
        if (f->ip->major == NETWORK_MAJOR)
            return net_change(src, n);
        return -EINVAL;
    }
    if (f->type == FD_INODE) {
        if (f->append)
            f->off = f->ip->size;
        word r = filewrite_at(f, src, n, f->off);
        if (r > 0)
            f->off = f->off + r;
        return r;
    }
    return -EBADF;
}
