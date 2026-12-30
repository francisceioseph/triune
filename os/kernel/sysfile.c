/* sysfile.c: the system calls about files and directories. Paths are
   relative to the directory of a dirfd, or to the working directory if it is
   AT_FDCWD (os/interface.md). */
#include "kernel.h"

#define AT_FDCWD -100
#define AT_REMOVEDIR 512
#define O_ACCMODE 3
#define O_WRONLY 1
#define O_RDWR 2
#define O_NOCTTY 256              /* 0400 */
#define O_CREAT 64
#define O_EXCL 128
#define O_TRUNC 512
#define O_APPEND 1024
#define O_NONBLOCK 2048           /* 04000 */
#define O_DIRECTORY 65536
#define O_NOFOLLOW 131072
#define O_CLOEXEC 524288          /* 02000000 */
#define O_CLOFORK 16777216        /* 0100000000 */
#define AT_SYMLINK_FOLLOW 1024
#define F_DUPFD 0
#define F_GETFD 1
#define F_SETFD 2
#define F_GETFL 3
#define F_SETFL 4
#define F_DUPFD_CLOEXEC 1030
#define F_DUPFD_CLOFORK 1031
#define FD_CLOEXEC 1
#define FD_CLOFORK 2
#define F_GETLK 5
#define F_SETLK 6
#define F_SETLKW 7
#define F_OFD_GETLK 36
#define F_OFD_SETLK 37
#define F_OFD_SETLKW 38
#define AT_EACCESS 512
#define SEEK_SET 0
#define SEEK_CUR 1
#define SEEK_END 2
#define S_IFDIR 16384             /* 0040000 */
#define S_IFREG 32768             /* 0100000 */
#define S_IFCHR 8192              /* 0020000 */
#define S_IFLNK 40960             /* 0120000 */
#define S_IFIFO 4096              /* 0010000 */
#define S_IFMT 61440              /* 0170000 */
#define S_IFSOCK 49152            /* 0140000 */

static char path[MAXPATH];
static char path2[MAXPATH];   /* the second path of renameat and linkat */
/* Where they start, or NULL for the working directory. The descriptor holds the
   inode until the call ends. */
static struct inode *base;
static struct inode *base2;

/* The file of descriptor arg n, or NULL. */
struct file *argfd(word n, word *pfd) {
    word fd = arg(n);
    if (fd < 0 || fd >= NOFILE)
        return NULL;
    struct file *f = myproc()->ofile[fd];
    if (f != NULL && pfd != NULL)
        *pfd = fd;
    /* Another thread may close it while this call sleeps. */
    if (f != NULL && myproc()->threads > 1) {
        word i = 0;
        while (mythread()->held[i] != NULL)
            i++;
        mythread()->held[i] = filedup(f);
    }
    return f;
}

/* The lowest free descriptor from least on, for f. */
static word fdalloc_from(struct file *f, word least) {
    struct proc *p = myproc();
    for (word fd = least; fd < NOFILE; fd++) {
        if (p->ofile[fd] == NULL) {
            p->ofile[fd] = f;
            p->cloexec[fd] = 0;
            return fd;
        }
    }
    return -EMFILE;
}

word fdalloc(struct file *f) {
    return fdalloc_from(f, 0);
}

/* Whether the process has room for a descriptor: 0, or −EMFILE. */
word fdfree(void) {
    for (word fd = 0; fd < NOFILE; fd++) {
        if (myproc()->ofile[fd] == NULL)
            return 0;
    }
    return -EMFILE;
}

/* Closes descriptor fd of p. The process has no lock on the file any more, even if it
   has it open in another way: so POSIX wants it. */
void fdclose(struct proc *p, word fd) {
    struct file *f = p->ofile[fd];
    p->ofile[fd] = NULL;
    if (f->type == FD_INODE)
        lock_drop(p, f->ip);
    fileclose(f);
}

/* What p->cloexec holds for the flags of an open. */
char closing(int flags) {
    return (char)(((flags & O_CLOEXEC) != 0 ? FD_CLOEXEC : 0)
                  + ((flags & O_CLOFORK) != 0 ? FD_CLOFORK : 0));
}

/* execve: closes the descriptors with O_CLOEXEC. */
void close_on_exec(struct proc *p) {
    for (word fd = 0; fd < NOFILE; fd++) {
        if (p->ofile[fd] != NULL && ((int)p->cloexec[fd] & FD_CLOEXEC))
            fdclose(p, fd);
    }
}

/* Copies the path of arg n to buf, and sets *from to the directory of the
   descriptor in arg d, or to NULL if there is none, or if the path does not
   need it. */
word path_at(word d, word n, char *buf, struct inode **from) {
    *from = NULL;
    word r = fetchstr(arg(n), buf, MAXPATH);
    if (r < 0)
        return r;
    if (buf[0] == 0)
        return -ENOENT;
    if (d < 0 || arg(d) == AT_FDCWD || buf[0] == '/')
        return 0;
    struct file *f = argfd(d, NULL);
    if (f == NULL)
        return -EBADF;
    if (f->type != FD_INODE || f->ip->type != T_DIR)
        return -ENOTDIR;
    *from = f->ip;
    return 0;
}

static word argpath(word d, word n) {
    return path_at(d, n, path, &base);
}

/* The second path of a call. */
static word argpath2(word d, word n) {
    return path_at(d, n, path2, &base2);
}

word sys_read(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    if (arg(2) < 0)
        return -EINVAL;
    return fileread(f, arg(1), arg(2));
}

word sys_write(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    if (arg(2) < 0)
        return -EINVAL;
    return filewrite(f, arg(1), arg(2));
}

/* pread(fd, buffer, n, offset) and pwrite: at that octet of a file, and the place of
   the descriptor stays. */
static word at_offset(word writing) {
    struct file *f = argfd(0, NULL);
    if (f == NULL || !(writing ? f->writable : f->readable))
        return -EBADF;
    if (f->type == FD_DEVICE && f->ip->major == NULL_MAJOR)
        return writing ? arg(2) : 0;
    if (f->type != FD_INODE)
        return -ESPIPE;
    if (arg(2) < 0 || arg(3) < 0)
        return -EINVAL;
    return writing ? filewrite_at(f, arg(1), arg(2), arg(3)) : fileread_at(f, arg(1), arg(2), arg(3));
}

word sys_pread(void) {
    return at_offset(0);
}

word sys_pwrite(void) {
    return at_offset(1);
}

word sys_close(void) {
    word fd;
    struct file *f = argfd(0, &fd);
    if (f == NULL)
        return -EBADF;
    fdclose(myproc(), fd);
    return 0;
}

word sys_dup(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    word fd = fdalloc(f);
    if (fd >= 0)
        filedup(f);
    return fd;
}

word sys_dup3(void) {
    struct file *f = argfd(0, NULL);
    word to = arg(1);
    if (f == NULL)
        return -EBADF;
    if (to < 0 || to >= NOFILE)
        return -EBADF;
    if (to == arg(0) || ((int)arg(2) & ~(O_CLOEXEC | O_CLOFORK)) != 0)
        return -EINVAL;
    struct proc *p = myproc();
    filedup(f);
    if (p->ofile[to] != NULL)
        fdclose(p, to);
    p->ofile[to] = f;
    p->cloexec[to] = closing((int)arg(2));
    return to;
}

/* fcntl(fd, command, value). */
word sys_fcntl(void) {
    word fd;
    struct file *f = argfd(0, &fd);
    if (f == NULL)
        return -EBADF;
    struct proc *p = myproc();
    word value = arg(2);
    if (arg(1) == F_DUPFD || arg(1) == F_DUPFD_CLOEXEC || arg(1) == F_DUPFD_CLOFORK) {
        if (value < 0 || value >= NOFILE)
            return -EINVAL;
        word to = fdalloc_from(f, value);
        if (to >= 0) {
            filedup(f);
            p->cloexec[to] = (char)(arg(1) == F_DUPFD_CLOEXEC   ? FD_CLOEXEC
                                    : arg(1) == F_DUPFD_CLOFORK ? FD_CLOFORK : 0);
        }
        return to;
    }
    if (arg(1) == F_GETFD)
        return (word)p->cloexec[fd];
    if (arg(1) == F_SETFD) {
        p->cloexec[fd] = (char)((int)value & (FD_CLOEXEC | FD_CLOFORK));
        return 0;
    }
    if (arg(1) >= F_GETLK && arg(1) <= F_SETLKW)
        return lock_call(f, value, (word)(arg(1) == F_GETLK), (word)(arg(1) == F_SETLKW), 0);
    if (arg(1) >= F_OFD_GETLK && arg(1) <= F_OFD_SETLKW)
        return lock_call(f, value, (word)(arg(1) == F_OFD_GETLK), (word)(arg(1) == F_OFD_SETLKW), 1);
    if (arg(1) == F_GETFL) {
        word mode = !f->writable ? 0 : f->readable ? (word)O_RDWR : (word)O_WRONLY;
        return mode + f->append * O_APPEND + f->nonblock * O_NONBLOCK;
    }
    if (arg(1) == F_SETFL) {
        /* The access and what open did stay. */
        f->append = (word)(((int)value & O_APPEND) != 0);
        f->nonblock = (word)(((int)value & O_NONBLOCK) != 0);
        return 0;
    }
    return -EINVAL;
}

/* Whether name is "." or "..". */
static word isdots(const char *name) {
    return (word)(name[0] == '.' && (name[1] == 0 || (name[1] == '.' && name[2] == 0)));
}

/* A new inode named by pth, from base, with mode less the umask, or the existing file
   when type is T_FILE; *made says which, if it is not NULL. With follow, the
   file is made where a symbolic link there points. Returns NULL and sets *err
   on failure. */
static struct inode *create(const char *pth, word type, word mode, word excl, word follow,
                            word *made, word *err) {
    char name[DIRSIZ + 1];
    struct inode *dp = nameiparent(base, pth, follow, name, err);
    if (dp == NULL)
        return NULL;
    struct inode *ip = dirlookup(dp, name, NULL, err);
    if (ip != NULL) {
        iput(dp);
        if (type == T_FILE && !excl && ip->type != T_DIR)
            return ip;
        if (ip->type == T_DIR && type == T_FILE)
            *err = -EISDIR;
        else
            *err = -EEXIST;
        iput(ip);
        return NULL;
    }
    if (*err == -ENOENT) {
        *err = may_change(dp, NULL);
        if (*err == 0)
            ip = ialloc(type, err);
    }
    if (ip == NULL) {
        iput(dp);
        return NULL;
    }
    own_new(ip, dp, mode);
    if (made != NULL)
        *made = 1;
    ip->nlink = 1;
    /* The disk may fill up at any of these: dp counts the link of ".." only
       when all are there. */
    word r = iupdate(ip);
    if (r == 0 && type == T_DIR) {
        r = diradd(ip, ".", ip->inum);
        if (r == 0)
            r = diradd(ip, "..", dp->inum);
    }
    if (r == 0)
        r = diradd(dp, name, ip->inum);
    if (r == 0 && type == T_DIR) {
        ip->nlink = 2;
        dp->nlink++;
        r = iupdate(ip);
        if (r == 0)
            r = iupdate(dp);
        if (r < 0) {
            iput(dp);
            iput(ip);
            *err = r;
            return NULL;
        }
    }
    iput(dp);
    if (r < 0) {
        ip->nlink = 0;
        iput(ip);
        *err = r;
        return NULL;
    }
    return ip;
}

/* bind: a new file of type socket. */
struct inode *make_socket(const char *name, word *err) {
    base = NULL;
    *err = begin_op();
    if (*err < 0)
        return NULL;
    struct inode *ip = create(name, T_SOCKET, 511, 1, 0, NULL, err);  /* 0777 */
    end_op();
    return ip;
}

/* Finds the terminal of device ip, which f opens; the first that the leader of
   a session opens becomes that of the session, unless flags has O_NOCTTY. */
static word open_terminal(struct file *f, struct inode *ip, int flags) {
    word err = -ENXIO;
    struct tty *t = NULL;
    if (ip->major == CONSOLE_MAJOR)
        t = tty_console();
    else if (ip->major == TTY_MAJOR)
        t = tty_mine();
    else if (ip->major == PTS_MAJOR)
        t = pty_slave(ip->minor, &err);
    else if (ip->major == PTMX_MAJOR)
        t = pty_new(&err);
    else
        return 0;
    if (t == NULL)
        return err;
    f->tty = t;
    f->master = (word)(ip->major == PTMX_MAJOR);
    if (!f->master)
        tty_opened(t, (word)((flags & O_NOCTTY) != 0));
    return 0;
}

/* Opens path, which argpath has copied. */
static word open_path(int flags, word perm) {
    int mode = flags & O_ACCMODE;
    word made = 0;
    struct inode *ip;
    if (flags & O_CREAT) {
        word err = 0;
        word excl = (word)((flags & O_EXCL) != 0);
        ip = create(path, T_FILE, perm, excl, (word)(!excl && (flags & O_NOFOLLOW) == 0),
                    &made, &err);
        if (ip == NULL)
            return err;
    } else {
        word err;
        ip = namei(base, path, (word)((flags & O_NOFOLLOW) == 0), &err);
        if (ip == NULL)
            return err;
    }
    if (ip->type == T_LINK) {     /* with O_NOFOLLOW */
        iput(ip);
        return -ELOOP;
    }
    if (ip->type == T_SOCKET) {   /* only connect opens one */
        iput(ip);
        return -ENXIO;
    }
    if (ip->type == T_DIR && mode != 0) {
        iput(ip);
        return -EISDIR;
    }
    if ((flags & O_DIRECTORY) && ip->type != T_DIR) {
        iput(ip);
        return -ENOTDIR;
    }
    word may = made ? 0 : allowed(ip, mode == O_RDWR ? MAY_READ + MAY_WRITE
                                      : mode == O_WRONLY ? MAY_WRITE : MAY_READ);
    if (may < 0) {
        iput(ip);
        return may;
    }
    if (mode != 0 && ip->type == T_FILE) {
        if (object_busy(ip->inum)) {
            iput(ip);
            return -ETXTBSY;
        }
        object_forget(ip->inum);
    }
    struct file *f = filealloc();
    if (f == NULL) {
        iput(ip);
        return -ENFILE;
    }
    word fd = fdalloc(f);
    if (fd < 0) {
        fileclose(f);
        iput(ip);
        return fd;
    }
    word there = ip->type == T_DEV ? open_terminal(f, ip, flags) : 0;
    if (ip->type == T_DEV && ip->major == TRACE_MAJOR) {
        f->trace = trace_open(&there);
        there = f->trace != NULL ? 0 : there;
    }
    if (there < 0) {
        myproc()->ofile[fd] = NULL;
        fileclose(f);
        iput(ip);
        return there;
    }
    if (ip->type == T_FIFO && ip->fifo == NULL && (ip->fifo = pipenew()) == NULL) {
        myproc()->ofile[fd] = NULL;
        fileclose(f);
        iput(ip);
        return -ENOMEM;
    }
    f->type = FD_INODE;
    if (ip->type == T_DEV) {
        f->type = FD_DEVICE;
        f->era = myproc()->euid == 0 ? -1 : console_era;
    }
    f->ip = ip;
    f->readable = (word)(mode != O_WRONLY);
    f->writable = (word)(mode == O_WRONLY || mode == O_RDWR);
    if (ip->type == T_FIFO) {     /* sys_openat waits for the other end */
        f->type = FD_PIPE;
        f->pipe = ip->fifo;
        pipe_open(f->pipe, f->readable, f->writable);
    }
    if ((flags & O_TRUNC) && ip->type == T_FILE && f->writable) {
        written(ip);
        itrunc(ip);
    }
    f->append = (word)((flags & O_APPEND) != 0);
    f->nonblock = (word)((flags & O_NONBLOCK) != 0);
    myproc()->cloexec[fd] = closing(flags);
    return fd;
}

word sys_openat(void) {
    word r = argpath(0, 1);
    if (r < 0)
        return r;
    int flags = (int)arg(2);
    if ((flags & (O_CREAT | O_TRUNC)) == 0)
        r = open_path(flags, 0);
    else if ((r = begin_op()) == 0) {
        r = open_path(flags, arg(3));
        end_op();
    }
    if (r < 0 || myproc()->ofile[r]->type != FD_PIPE)
        return r;
    /* A fifo waits for its other end, and not in the middle of a step of the journal. */
    struct file *f = filedup(myproc()->ofile[r]);
    word err = pipe_meet(f->pipe, f->readable, f->writable, f->nonblock);
    if (err < 0 && myproc()->ofile[r] == f)
        fdclose(myproc(), r);
    fileclose(f);
    return err < 0 ? err : r;
}

/* mknodat(dirfd, path, mode, device): a fifo, or an empty file. The devices are made
   with the disk. */
word sys_mknodat(void) {
    word r = argpath(0, 1);
    if (r < 0)
        return r;
    word kind = (word)((int)arg(2) & S_IFMT);
    if (kind != 0 && kind != S_IFREG && kind != S_IFIFO)
        return kind == S_IFCHR ? -EPERM : -EINVAL;
    word err = 0;
    struct inode *ip = create(path, kind == S_IFIFO ? T_FIFO : T_FILE, (word)((int)arg(2) & 4095), 1,
                              0, NULL, &err);
    if (ip == NULL)
        return err;
    iput(ip);
    return 0;
}

word sys_sync(void) {
    log_commit();                 /* sync has no way to fail */
    return 0;
}

/* fsync(fd) and fdatasync(fd): a file or a directory. What mappings wrote to
   the file goes too. All that changed before the call goes to the disk. */
word sys_fsync(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    if (f->type != FD_INODE)
        return -EINVAL;
    struct object *o = f->ip->mapped;
    word r = o != NULL ? object_sync(o, 0, (f->ip->size + PAGE - 1) / PAGE) : 0;
    word err = log_commit();
    return r < 0 ? r : err;
}

word sys_mkdirat(void) {
    word r = argpath(0, 1);
    if (r < 0)
        return r;
    word err = 0;
    struct inode *ip = create(path, T_DIR, (word)((int)arg(2) & 1023), 1, 0, NULL, &err);
    if (ip == NULL)
        return err;
    iput(ip);
    return 0;
}

/* Whether directory dp holds only "." and ".."; or −EIO. */
static word isdirempty(struct inode *dp) {
    char name[DIRSIZ + 1];
    word inum;
    word off = 0;
    while ((off = dirent_at(dp, off, 1, &inum, name)) >= 0) {
        if (!isdots(name))
            return 0;
    }
    return off == -1 ? 1 : off;
}

/* Takes away a link of ip. The last of a directory takes its "." with it,
   which counts too (ADR-0029). */
static word unlinked(struct inode *ip) {
    if (ip->type == T_DIR)
        ip->nlink = 0;
    else
        ip->nlink--;
    ip->ctime = now_seconds();
    return iupdate(ip);
}

word sys_unlinkat(void) {
    word r = argpath(0, 1);
    if (r < 0)
        return r;
    if (arg(2) != 0 && arg(2) != AT_REMOVEDIR)
        return -EINVAL;
    word rmdir = (word)(arg(2) != 0);
    char name[DIRSIZ + 1];
    word err = 0;
    struct inode *dp = nameiparent(base, path, 0, name, &err);
    if (dp == NULL)
        return err;
    if (isdots(name)) {
        iput(dp);
        return -EINVAL;
    }
    word off;
    struct inode *ip = dirlookup(dp, name, &off, &err);
    if (ip == NULL) {
        iput(dp);
        return err;
    }
    err = may_change(dp, ip);
    if (err != 0)
        ;
    else if (ip->type == T_DIR && !rmdir)
        err = -EISDIR;
    else if (ip->type != T_DIR && rmdir)
        err = -ENOTDIR;
    else if (ip->type == T_DIR) {
        word empty = isdirempty(ip);
        err = empty == 1 ? 0 : empty == 0 ? -ENOTEMPTY : empty;
    }
    if (err == 0)
        err = dirremove(dp, off);
    if (err == 0) {
        if (ip->type == T_DIR) {
            dp->nlink--;
            err = iupdate(dp);
        }
        r = unlinked(ip);
        if (err == 0)
            err = r;
    }
    iput(ip);
    iput(dp);
    return err;
}

/* Whether directory dp is the directory of inode number inum or lies
   inside it; or −errno. */
static word inside(struct inode *dp, word inum) {
    struct inode *cur = idup(dp);
    for (;;) {
        if (cur->inum == inum) {
            iput(cur);
            return 1;
        }
        word err = 0;
        struct inode *up = dirlookup(cur, "..", NULL, &err);
        if (up == NULL || up->inum == cur->inum) {
            if (up != NULL)
                iput(up);
            iput(cur);
            return err;
        }
        iput(cur);
        cur = up;
    }
}

/* Checks that ip may replace the existing target, and releases the
   target's link: returns 0, or −errno. dp is the target's directory. */
static word replace(struct inode *dp, struct inode *ip, struct inode *target) {
    if (ip->type == T_DIR && target->type != T_DIR)
        return -ENOTDIR;
    if (ip->type != T_DIR && target->type == T_DIR)
        return -EISDIR;
    if (target->type == T_DIR) {
        word empty = isdirempty(target);
        if (empty != 1)
            return empty == 0 ? -ENOTEMPTY : empty;
        dp->nlink--;
        word r = iupdate(dp);
        if (r < 0)
            return r;
    }
    return unlinked(target);
}

/* renameat(olddirfd, old, newdirfd, new): moves the entry old to new,
   replacing a file, or an empty directory, that new names. */
word sys_renameat(void) {
    word r = argpath(0, 1);
    if (r == 0)
        r = argpath2(2, 3);
    if (r < 0)
        return r;
    char oname[DIRSIZ + 1], nname[DIRSIZ + 1];
    word err = 0;
    struct inode *odp = nameiparent(base, path, 0, oname, &err);
    if (odp == NULL)
        return err;
    word ooff;
    err = -EINVAL;
    struct inode *ip = isdots(oname) ? NULL : dirlookup(odp, oname, &ooff, &err);
    if (ip == NULL) {
        iput(odp);
        return err;
    }
    err = 0;
    struct inode *ndp = nameiparent(base2, path2, 0, nname, &err);
    if (ndp != NULL) {
        if (isdots(nname))
            err = -EINVAL;
        else if (ip->type == T_DIR) {
            word in = inside(ndp, ip->inum);
            err = in == 1 ? -EINVAL : in;
        }
        if (err == 0)
            err = may_change(odp, ip);
        /* A directory that moves gets another "..". */
        if (err == 0 && ip->type == T_DIR && odp->inum != ndp->inum)
            err = allowed(ip, MAY_WRITE);
    }
    word noff = 0;
    struct inode *target = NULL;
    if (err == 0) {
        target = dirlookup(ndp, nname, &noff, &err);
        if (err == -ENOENT)
            err = 0;
        if (err == 0)
            err = may_change(ndp, target != NULL && target->inum != ip->inum ? target : NULL);
    }
    if (err == 0 && target != NULL && target->inum != ip->inum)
        err = replace(ndp, ip, target);
    if (err == 0 && (target == NULL || target->inum != ip->inum)) {
        if (target != NULL)
            err = dirset(ndp, noff, ip->inum);
        else
            err = diradd(ndp, nname, ip->inum);
        if (err == 0) {
            err = dirremove(odp, ooff);
            if (err == 0 && ip->type == T_DIR && odp->inum != ndp->inum) {
                odp->nlink--;
                ndp->nlink++;
                word up;
                struct inode *old = dirlookup(ip, "..", &up, &err);
                if (old != NULL) {
                    iput(old);
                    err = dirset(ip, up, ndp->inum);
                }
                if (err == 0)
                    err = iupdate(odp);
                if (err == 0)
                    err = iupdate(ndp);
            }
            if (err == 0) {
                ip->ctime = now_seconds();
                err = iupdate(ip);
            }
        }
    }
    if (target != NULL)
        iput(target);
    if (ndp != NULL)
        iput(ndp);
    iput(ip);
    iput(odp);
    return err;
}

/* Whether name may be added to directory dp: 0, or −errno. */
static word addition(struct inode *dp, const char *name) {
    word err = 0;
    struct inode *there = dirlookup(dp, name, NULL, &err);
    if (there != NULL) {
        iput(there);
        return -EEXIST;
    }
    return err == -ENOENT ? may_change(dp, NULL) : err;
}

/* symlinkat(target, newdirfd, path): a symbolic link, which may point to
   nothing. */
word sys_symlinkat(void) {
    word r = argpath(1, 2);
    if (r < 0)
        return r;
    word n = fetchstr(arg(0), path2, MAXPATH);
    if (n <= 0)
        return n == 0 ? -ENOENT : n;
    word err = 0;
    struct inode *ip = create(path, T_LINK, 0, 1, 0, NULL, &err);
    if (ip == NULL)
        return err;
    r = writei(ip, 0, (word)path2, 0, n);
    if (r != n) {
        /* No room for the target: the link goes again. */
        char name[DIRSIZ + 1];
        word off;
        struct inode *dp = nameiparent(base, path, 0, name, &err);
        struct inode *same = dp != NULL ? dirlookup(dp, name, &off, &err) : NULL;
        if (same != NULL) {
            dirremove(dp, off);
            unlinked(ip);
            iput(same);
        }
        if (dp != NULL)
            iput(dp);
    }
    iput(ip);
    return r == n ? 0 : r < 0 ? r : -ENOSPC;
}

/* readlinkat(dirfd, path, buf, size): the target, without a 0 after it, cut
   at size octets. */
word sys_readlinkat(void) {
    word r = argpath(0, 1);
    if (r < 0)
        return r;
    if (arg(3) <= 0)
        return -EINVAL;
    word err;
    struct inode *ip = namei(base, path, 0, &err);
    if (ip == NULL)
        return err;
    word n = ip->type == T_LINK ? readtarget(ip, path2) : -EINVAL;
    if (n > 0)
        iread(ip);
    iput(ip);
    if (n > arg(3))
        n = arg(3);
    if (n > 0 && copyout(myproc()->space, arg(2), (tryte *)path2, n) < 0)
        return -EFAULT;
    return n;
}

/* linkat(olddirfd, old, newdirfd, new, flags): a new name for the file
   old, or for the symbolic link old unless AT_SYMLINK_FOLLOW is in flags.
   Directories cannot be linked. */
word sys_linkat(void) {
    word r = argpath(0, 1);
    if (r == 0)
        r = argpath2(2, 3);
    if (r < 0)
        return r;
    if (arg(4) != 0 && arg(4) != AT_SYMLINK_FOLLOW)
        return -EINVAL;
    word err = 0;
    struct inode *ip = namei(base, path, (word)(arg(4) != 0), &err);
    if (ip == NULL)
        return err;
    if (ip->type == T_DIR) {
        iput(ip);
        return -EPERM;
    }
    char name[DIRSIZ + 1];
    struct inode *dp = nameiparent(base2, path2, 0, name, &err);
    if (dp != NULL)
        err = addition(dp, name);
    if (err == 0)
        err = diradd(dp, name, ip->inum);
    if (err == 0) {
        ip->nlink++;
        ip->ctime = now_seconds();
        err = iupdate(ip);
    }
    if (dp != NULL)
        iput(dp);
    iput(ip);
    return err;
}

/* Whether the user and the group may use the file of path so. */
static word access_as(word uid, word gid) {
    word r = argpath(0, 1);
    if (r < 0)
        return r;
    if (arg(2) < 0 || arg(2) > 7)
        return -EINVAL;
    word err;
    struct inode *ip = namei(base, path, 1, &err);
    if (ip == NULL)
        return err;
    err = allowed_to(ip, uid, gid, arg(2));
    iput(ip);
    return err;
}

/* faccessat(dirfd, path, mode): as the real user, which only a set-user-ID
   program tells from the effective one. */
word sys_faccessat(void) {
    return access_as(myproc()->uid, myproc()->gid);
}

/* faccessat2(dirfd, path, mode, flags): as the effective one with AT_EACCESS. */
word sys_faccessat2(void) {
    if (arg(3) == 0)
        return sys_faccessat();
    return arg(3) == AT_EACCESS ? access_as(myproc()->euid, myproc()->egid) : -EINVAL;
}

/* fchmodat(dirfd, path, mode) and fchmod(fd, mode). */
word sys_fchmodat(void) {
    word r = argpath(0, 1);
    if (r < 0)
        return r;
    word err;
    struct inode *ip = namei(base, path, 1, &err);
    if (ip == NULL)
        return err;
    r = change_mode(ip, arg(2));
    iput(ip);
    return r;
}

word sys_fchmod(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    return f->ip == NULL ? -EINVAL : change_mode(f->ip, arg(1));
}

/* fchownat(dirfd, path, uid, gid, flags) and fchown(fd, uid, gid). */
word sys_fchownat(void) {
    word r = argpath(0, 1);
    if (r < 0)
        return r;
    if (arg(4) != 0 && arg(4) != AT_SYMLINK_NOFOLLOW)
        return -EINVAL;
    word err;
    struct inode *ip = namei(base, path, (word)(arg(4) == 0), &err);
    if (ip == NULL)
        return err;
    r = change_owner(ip, arg(2), arg(3));
    iput(ip);
    return r;
}

word sys_fchown(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    return f->ip == NULL ? -EINVAL : change_owner(f->ip, arg(1), arg(2));
}

/* ftruncate(fd, length): a file open for writing. */
word sys_ftruncate(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    if (f->type != FD_INODE || f->ip->type != T_FILE || !f->writable)
        return -EINVAL;
    written(f->ip);
    return itruncate(f->ip, arg(1));
}

/* Makes ip the working directory, and takes the caller's hold of it. */
static word change_dir(struct inode *ip) {
    word err = ip->type == T_DIR ? allowed(ip, MAY_EXEC) : -ENOTDIR;
    if (err < 0) {
        iput(ip);
        return err;
    }
    struct proc *p = myproc();
    iput(p->cwd);
    p->cwd = ip;
    return 0;
}

word sys_chdir(void) {
    word r = argpath(-1, 0);
    if (r < 0)
        return r;
    word err;
    struct inode *ip = namei(base, path, 1, &err);
    return ip == NULL ? err : change_dir(ip);
}

word sys_fchdir(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    return f->type != FD_INODE ? -ENOTDIR : change_dir(idup(f->ip));
}

/* The name of the entry of directory dp for inode inum, with a 0 after it.
   Returns its length, −ENOENT or −EIO. */
static word name_in(struct inode *dp, word inum, char *name) {
    word i;
    word off = 0;
    while ((off = dirent_at(dp, off, 1, &i, name)) >= 0) {
        if (i == inum && !isdots(name))
            return strlen_k(name);
    }
    return off == -1 ? -ENOENT : off;
}

/* getcwd: goes up from the working directory by "..", looking in each
   directory for the name of the last. So the path is right after a rename
   of any of them (ADR-0077). */
word sys_getcwd(void) {
    static char out[PAGE];
    struct proc *p = myproc();
    if (p->cwd->nlink == 0)
        return -ENOENT;
    word at = PAGE - 1;           /* where the path begins, which grows down */
    out[at] = 0;
    word err = 0;
    struct inode *cur = idup(p->cwd);
    while (err == 0 && cur->inum != ROOTINO) {
        char name[DIRSIZ + 1];
        struct inode *up = dirlookup(cur, "..", NULL, &err);
        if (up == NULL)
            break;
        word len = name_in(up, cur->inum, name);
        iput(cur);
        cur = up;
        if (len < 0)
            err = len;
        else if (at < len + 1)
            err = -ENAMETOOLONG;
        else {
            at = at - len - 1;
            out[at] = '/';
            for (word i = 0; i < len; i++)
                out[at + 1 + i] = name[i];
        }
    }
    iput(cur);
    if (err < 0)
        return err;
    if (at == PAGE - 1) {
        at--;
        out[at] = '/';
    }
    word len = PAGE - at;
    if (arg(1) < len)
        return -ERANGE;
    if (copyout(p->space, arg(0), (tryte *)out + at, len) < 0)
        return -EFAULT;
    return len;
}

/* Writes v as n octets, least significant first. */
void set_octets(tryte *dst, word v, word n) {
    for (word i = 0; i < n; i++) {
        word o = v % 256;
        if (o < 0)
            o = o + 256;
        dst[i] = (tryte)o;
        v = (v - o) / 256;
    }
}

word sys_pipe2(void) {
    int flags = (int)arg(1);
    if ((flags & ~(O_CLOEXEC | O_CLOFORK | O_NONBLOCK)) != 0)
        return -EINVAL;
    struct file *f0;
    struct file *f1;
    word r = pipealloc(&f0, &f1);
    if (r < 0)
        return r;
    word fd0 = fdalloc(f0);
    word fd1 = fd0 < 0 ? fd0 : fdalloc(f1);
    tryte out[8];
    set_octets(out, fd0, 4);
    set_octets(out + 4, fd1, 4);
    if (fd1 < 0 || copyout(myproc()->space, arg(0), out, 8) < 0) {
        struct proc *p = myproc();
        if (fd0 >= 0)
            p->ofile[fd0] = NULL;
        if (fd1 >= 0)
            p->ofile[fd1] = NULL;
        fileclose(f0);
        fileclose(f1);
        if (fd1 < 0)
            return -EMFILE;
        return -EFAULT;
    }
    myproc()->cloexec[fd0] = closing(flags);
    myproc()->cloexec[fd1] = closing(flags);
    f0->nonblock = (word)((flags & O_NONBLOCK) != 0);
    f1->nonblock = f0->nonblock;
    return 0;
}

/* Copies struct stat of os/interface.md, 64 octets, for the file ip, or for one
   without a name, of the kind given, if ip is NULL, to user address dst. */
static word copy_stat(struct inode *ip, word nameless, word dst) {
    tryte st[64];
    memset_t(st, 0, 64);
    if (ip == NULL) {
        set_octets(st + 16, nameless, 4);
        set_octets(st + 20, 1, 4);
    } else {
        word kind = ip->type == T_DIR ? S_IFDIR : ip->type == T_DEV ? S_IFCHR
                  : ip->type == T_LINK ? S_IFLNK : ip->type == T_SOCKET ? S_IFSOCK
                  : ip->type == T_FIFO ? S_IFIFO : S_IFREG;
        set_octets(st, 1, 8);
        set_octets(st + 8, ip->inum, 8);
        set_octets(st + 16, kind + ip->mode, 4);
        set_octets(st + 20, ip->nlink, 4);
        set_octets(st + 24, ip->size, 8);
        set_octets(st + 32, ip->mtime, 8);
        set_octets(st + 40, ip->uid, 4);
        set_octets(st + 44, ip->gid, 4);
        set_octets(st + 48, ip->atime, 8);
        set_octets(st + 56, ip->ctime, 8);
    }
    return copyout(myproc()->space, dst, st, 64) < 0 ? -EFAULT : 0;
}

word sys_fstat(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    if (f->type == FD_SOCKET)
        return copy_stat(NULL, S_IFSOCK + 511, arg(1));               /* 0777 */
    return copy_stat(f->ip, S_IFIFO + 384, arg(1));                   /* 0600 */
}

/* newfstatat(dirfd, path, st, flags): of the symbolic link itself with
   AT_SYMLINK_NOFOLLOW. */
word sys_newfstatat(void) {
    word r = argpath(0, 1);
    if (r < 0)
        return r;
    if (arg(3) != 0 && arg(3) != AT_SYMLINK_NOFOLLOW)
        return -EINVAL;
    word err;
    struct inode *ip = namei(base, path, (word)(arg(3) == 0), &err);
    if (ip == NULL)
        return err;
    r = copy_stat(ip, 0, arg(2));
    iput(ip);
    return r;
}

/* getdents64: struct linux_dirent64 records, each a multiple of 8 octets. */
word sys_getdents64(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    if (f->type != FD_INODE || f->ip->type != T_DIR)
        return -ENOTDIR;
    word dst = arg(1);
    word count = arg(2);
    word done = 0;
    char name[DIRSIZ + 1];
    tryte rec[288];
    for (;;) {
        word inum;
        /* A record at the offset may have gone since the last call. */
        word next = dirent_at(f->ip, f->off, (word)(done > 0), &inum, name);
        if (next == -EIO && done == 0)
            return next;
        if (next < 0)
            break;
        word len = strlen_k(name);
        word reclen = (19 + len + 1 + 7) / 8 * 8;
        if (done + reclen > count) {
            if (done == 0)
                return -EINVAL;
            break;
        }
        struct inode *ip = iget(inum);
        word dtype = 0;           /* unknown, if the inode cannot be read */
        if (ilock(ip) == 0)
            dtype = 8;
        if (dtype != 0 && ip->type == T_DIR)
            dtype = 4;
        else if (dtype != 0 && ip->type == T_DEV)
            dtype = 2;
        else if (dtype != 0 && ip->type == T_LINK)
            dtype = 10;
        else if (dtype != 0 && ip->type == T_SOCKET)
            dtype = 12;
        else if (dtype != 0 && ip->type == T_FIFO)
            dtype = 1;
        iput(ip);
        memset_t(rec, 0, reclen);
        set_octets(rec, inum, 8);
        set_octets(rec + 8, next, 8);
        set_octets(rec + 16, reclen, 2);
        set_octets(rec + 18, dtype, 1);
        for (word i = 0; i < len; i++)
            rec[19 + i] = (tryte)(int)name[i];
        if (copyout(myproc()->space, dst + done, rec, reclen) < 0)
            return -EFAULT;
        done = done + reclen;
        f->off = next;
    }
    if (done > 0)
        iread(f->ip);
    return done;
}

word sys_lseek(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    if (f->type == FD_DEVICE && f->ip->major == NULL_MAJOR)
        return 0;
    if (f->type != FD_INODE)
        return -ESPIPE;
    word whence = arg(2);
    word base = -1;
    if (whence == SEEK_SET)
        base = 0;
    else if (whence == SEEK_CUR)
        base = f->off;
    else if (whence == SEEK_END)
        base = f->ip->size;
    if (base < 0)
        return -EINVAL;
    word off = base + arg(1);
    if (off < 0)
        return -EINVAL;
    f->off = off;
    return off;
}

/* ioctl(fd, request, arg): the console answers about its terminal and
   its foreground group, and the screen about its size and its cursor;
   anything else is ENOTTY. */
word sys_ioctl(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    if (f->type != FD_DEVICE)
        return -ENOTTY;
    if (taken_away(f))
        return -EIO;
    if (f->tty != NULL)
        return f->master ? pty_ioctl(f->tty, arg(1), arg(2)) : tty_ioctl(f->tty, arg(1), arg(2));
    if (f->trace != NULL)
        return trace_ioctl(f->trace, arg(1), arg(2));
    if (f->ip->major == SCREEN_MAJOR)
        return screenioctl(arg(1), arg(2));
    return -ENOTTY;
}

/* statfs(path, st) and fstatfs(fd, st): how full the one file system is, 32 octets. */
static word put_room(word addr) {
    word of[4];
    tryte out[32];
    word err = fs_room(of);
    for (word i = 0; i < 4; i++)
        set_octets(out + 8 * i, of[i], 8);
    return err < 0 ? err : copyout(myproc()->space, addr, out, 32) < 0 ? -EFAULT : 0;
}

word sys_statfs(void) {
    word r = argpath(-1, 0);
    if (r < 0)
        return r;
    word err;
    struct inode *ip = namei(base, path, 1, &err);
    if (ip == NULL)
        return err;
    iput(ip);
    return put_room(arg(1));
}

word sys_fstatfs(void) {
    return argfd(0, NULL) == NULL ? -EBADF : put_room(arg(1));
}
