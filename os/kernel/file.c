/* file.c: open files. A file is a pipe, an inode, or a device; several
   descriptors, in one process or several, may share it. */
#include "kernel.h"

static struct file files[NFILE];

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
            f->pipe = NULL;
            f->ip = NULL;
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
    if (f->type == FD_PIPE)
        pipeclose(f->pipe, f->writable);
    else if (f->type == FD_INODE || f->type == FD_DEVICE)
        iput(f->ip);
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

/* Reads at most n octets to user address dst. */
word fileread(struct file *f, word dst, word n) {
    if (!f->readable)
        return -EBADF;
    if (f->type == FD_PIPE)
        return piperead(f->pipe, dst, n);
    if (f->type == FD_DEVICE) {
        if (f->ip->major == CONSOLE_MAJOR)
            return consoleread(dst, n);
        if (f->ip->major == POINTER_MAJOR)
            return pointerread(dst, n);
        if (f->ip->major == NULL_MAJOR)
            return 0;
        return -EINVAL;
    }
    if (f->type == FD_INODE) {
        if (f->ip->type == T_DIR)
            return -EISDIR;
        word r = readi(f->ip, 1, dst, f->off, n);
        if (r > 0)
            f->off = f->off + r;
        return r;
    }
    return -EBADF;
}

/* Writes n octets from user address src. */
word filewrite(struct file *f, word src, word n) {
    if (!f->writable)
        return -EBADF;
    if (f->type == FD_PIPE)
        return pipewrite(f->pipe, src, n);
    if (f->type == FD_DEVICE) {
        if (f->ip->major == CONSOLE_MAJOR)
            return consolewrite(src, n);
        if (f->ip->major == SCREEN_MAJOR)
            return screenwrite(src, n);
        if (f->ip->major == NULL_MAJOR)
            return n;             /* takes everything, and does not look at it */
        return -EINVAL;
    }
    if (f->type == FD_INODE) {
        if (f->append)
            f->off = f->ip->size;
        word r = writei(f->ip, 1, src, f->off, n);
        if (r > 0)
            f->off = f->off + r;
        return r;
    }
    return -EBADF;
}
