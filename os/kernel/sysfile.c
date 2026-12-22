/* sysfile.c: the system calls about files and directories. Paths are
   relative to the working directory; a dirfd other than AT_FDCWD is
   refused with EINVAL unless the path is absolute (os/interface.md). */
#include "kernel.h"

#define AT_FDCWD -100
#define AT_REMOVEDIR 512
#define O_ACCMODE 3
#define O_WRONLY 1
#define O_RDWR 2
#define O_CREAT 64
#define O_EXCL 128
#define O_TRUNC 512
#define O_APPEND 1024
#define O_DIRECTORY 65536
#define SEEK_SET 0
#define SEEK_CUR 1
#define SEEK_END 2
#define S_IFDIR 16877             /* 0040755 */
#define S_IFREG 33261             /* 0100755 */
#define S_IFCHR 8630              /* 0020666 */
#define S_IFIFO 4480              /* 0010600 */
#define DIRENT_TRYTES_K 27        /* a directory entry: ".." is the second */

static char path[MAXPATH];
static char path2[MAXPATH];   /* the second path of renameat and linkat */

/* The file of descriptor arg n, or NULL. */
static struct file *argfd(word n, word *pfd) {
    word fd = arg(n);
    if (fd < 0 || fd >= NOFILE)
        return NULL;
    struct file *f = myproc()->ofile[fd];
    if (f != NULL && pfd != NULL)
        *pfd = fd;
    return f;
}

static word fdalloc(struct file *f) {
    struct proc *p = myproc();
    for (word fd = 0; fd < NOFILE; fd++) {
        if (p->ofile[fd] == NULL) {
            p->ofile[fd] = f;
            return fd;
        }
    }
    return -EMFILE;
}

/* Copies the path of arg n, checking the dirfd of arg d if d ≥ 0. */
static word argpath(word d, word n) {
    word r = fetchstr(arg(n), path, MAXPATH);
    if (r < 0)
        return r;
    if (d >= 0 && arg(d) != AT_FDCWD && path[0] != '/')
        return -EINVAL;
    if (path[0] == 0)
        return -ENOENT;
    return 0;
}

/* Copies the second path, of arg n, checking the dirfd of arg d. */
static word argpath2(word d, word n) {
    word r = fetchstr(arg(n), path2, MAXPATH);
    if (r < 0)
        return r;
    if (arg(d) != AT_FDCWD && path2[0] != '/')
        return -EINVAL;
    if (path2[0] == 0)
        return -ENOENT;
    return 0;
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

word sys_close(void) {
    word fd;
    struct file *f = argfd(0, &fd);
    if (f == NULL)
        return -EBADF;
    myproc()->ofile[fd] = NULL;
    fileclose(f);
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
    if (to < 0 || to >= NOFILE || to == arg(0))
        return -EINVAL;
    struct proc *p = myproc();
    if (p->ofile[to] != NULL)
        fileclose(p->ofile[to]);
    p->ofile[to] = filedup(f);
    return to;
}

/* A new inode named by path, or the existing file when type is T_FILE.
   Returns NULL and sets *err on failure. */
static struct inode *create(const char *pth, word type, word excl, word *err) {
    char name[DIRSIZ + 1];
    struct inode *dp = nameiparent(pth, name, err);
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
    if (*err == -ENOENT)
        ip = ialloc(type, err);
    if (ip == NULL) {
        iput(dp);
        return NULL;
    }
    ip->nlink = 1;
    /* The disk may fill up at any of these: dp counts the link of ".." only
       when all are there. */
    word r = iupdate(ip);
    if (r == 0 && type == T_DIR) {
        r = dirlink(ip, ".", ip->inum);
        if (r == 0)
            r = dirlink(ip, "..", dp->inum);
    }
    if (r == 0)
        r = dirlink(dp, name, ip->inum);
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

/* Opens path, which argpath has copied. */
static word open_path(int flags) {
    int mode = flags & O_ACCMODE;
    struct inode *ip;
    if (flags & O_CREAT) {
        word err = 0;
        ip = create(path, T_FILE, (word)((flags & O_EXCL) != 0), &err);
        if (ip == NULL)
            return err;
    } else {
        word err;
        ip = namei(path, &err);
        if (ip == NULL)
            return err;
    }
    if (ip->type == T_DIR && mode != 0) {
        iput(ip);
        return -EISDIR;
    }
    if ((flags & O_DIRECTORY) && ip->type != T_DIR) {
        iput(ip);
        return -ENOTDIR;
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
    f->type = FD_INODE;
    if (ip->type == T_DEV)
        f->type = FD_DEVICE;
    f->ip = ip;
    f->readable = (word)(mode != O_WRONLY);
    f->writable = (word)(mode == O_WRONLY || mode == O_RDWR);
    if ((flags & O_TRUNC) && ip->type == T_FILE && f->writable)
        itrunc(ip);
    f->append = (word)((flags & O_APPEND) != 0);
    return fd;
}

word sys_openat(void) {
    word r = argpath(0, 1);
    if (r < 0)
        return r;
    int flags = (int)arg(2);
    if ((flags & (O_CREAT | O_TRUNC)) == 0)
        return open_path(flags);
    r = begin_op();
    if (r == 0) {
        r = open_path(flags);
        end_op();
    }
    return r;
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
    struct inode *ip = create(path, T_DIR, 1, &err);
    if (ip == NULL)
        return err;
    iput(ip);
    return 0;
}

/* Whether directory dp holds only "." and ".."; or −EIO. */
static word isdirempty(struct inode *dp) {
    char name[DIRSIZ + 1];
    word inum;
    word off = 2 * 27;
    while ((off = dirent_at(dp, off, &inum, name)) >= 0) {
        if (inum != 0)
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
    return iupdate(ip);
}

word sys_unlinkat(void) {
    word r = argpath(0, 1);
    if (r < 0)
        return r;
    word rmdir = (word)(((int)arg(2) & AT_REMOVEDIR) != 0);
    char name[DIRSIZ + 1];
    word err = 0;
    struct inode *dp = nameiparent(path, name, &err);
    if (dp == NULL)
        return err;
    if (strncmp_k(name, ".", DIRSIZ) == 0 || strncmp_k(name, "..", DIRSIZ) == 0) {
        iput(dp);
        return -EINVAL;
    }
    word off;
    struct inode *ip = dirlookup(dp, name, &off, &err);
    if (ip == NULL) {
        iput(dp);
        return err;
    }
    err = 0;
    if (ip->type == T_DIR && !rmdir)
        err = -EISDIR;
    else if (ip->type != T_DIR && rmdir)
        err = -ENOTDIR;
    else if (ip->type == T_DIR) {
        word empty = isdirempty(ip);
        err = empty == 1 ? 0 : empty == 0 ? -ENOTEMPTY : empty;
    }
    if (err == 0)
        err = dirset(dp, off, "", 0);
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

/* Whether name is "." or "..". */
static word isdots(const char *name) {
    return (word)(strncmp_k(name, ".", DIRSIZ) == 0 || strncmp_k(name, "..", DIRSIZ) == 0);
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
    struct inode *odp = nameiparent(path, oname, &err);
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
    struct inode *ndp = nameiparent(path2, nname, &err);
    if (ndp != NULL) {
        if (isdots(nname))
            err = -EINVAL;
        else if (ip->type == T_DIR) {
            word in = inside(ndp, ip->inum);
            err = in == 1 ? -EINVAL : in;
        }
    }
    word noff = 0;
    struct inode *target = NULL;
    if (err == 0) {
        target = dirlookup(ndp, nname, &noff, &err);
        if (err == -ENOENT)
            err = 0;
    }
    if (err == 0 && target != NULL && target->inum != ip->inum)
        err = replace(ndp, ip, target);
    if (err == 0 && (target == NULL || target->inum != ip->inum)) {
        if (target != NULL)
            err = dirset(ndp, noff, nname, ip->inum);
        else
            err = dirlink(ndp, nname, ip->inum);
        if (err == 0) {
            err = dirset(odp, ooff, "", 0);
            if (err == 0 && ip->type == T_DIR && odp->inum != ndp->inum) {
                odp->nlink--;
                ndp->nlink++;
                err = dirset(ip, DIRENT_TRYTES_K, "..", ndp->inum);
                if (err == 0)
                    err = iupdate(odp);
                if (err == 0)
                    err = iupdate(ndp);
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

/* linkat(olddirfd, old, newdirfd, new, flags): a new name for the file
   old. Directories cannot be linked. */
word sys_linkat(void) {
    word r = argpath(0, 1);
    if (r == 0)
        r = argpath2(2, 3);
    if (r < 0)
        return r;
    word err = 0;
    struct inode *ip = namei(path, &err);
    if (ip == NULL)
        return err;
    if (ip->type == T_DIR) {
        iput(ip);
        return -EPERM;
    }
    char name[DIRSIZ + 1];
    struct inode *dp = nameiparent(path2, name, &err);
    if (dp != NULL)
        err = isdots(name) ? -EEXIST : dirlink(dp, name, ip->inum);
    if (err == 0) {
        ip->nlink++;
        err = iupdate(ip);
    }
    if (dp != NULL)
        iput(dp);
    iput(ip);
    return err;
}

/* faccessat(dirfd, path, mode): files have no permissions, so every
   process may do anything with a file that exists. */
word sys_faccessat(void) {
    word r = argpath(0, 1);
    if (r < 0)
        return r;
    if (arg(2) < 0 || arg(2) > 7)
        return -EINVAL;
    word err;
    struct inode *ip = namei(path, &err);
    if (ip == NULL)
        return err;
    iput(ip);
    return 0;
}

/* ftruncate(fd, length): a file open for writing. */
word sys_ftruncate(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    if (f->type != FD_INODE || f->ip->type != T_FILE || !f->writable)
        return -EINVAL;
    return itruncate(f->ip, arg(1));
}

word sys_chdir(void) {
    word r = argpath(-1, 0);
    if (r < 0)
        return r;
    word err;
    struct inode *ip = namei(path, &err);
    if (ip == NULL)
        return err;
    if (ip->type != T_DIR) {
        iput(ip);
        return -ENOTDIR;
    }
    struct proc *p = myproc();
    iput(p->cwd);
    p->cwd = ip;
    return 0;
}

/* The name of the entry of directory dp for inode inum, with a 0 after it.
   Returns its length, −ENOENT or −EIO. */
static word name_in(struct inode *dp, word inum, char *name) {
    word i;
    word off = 0;
    while ((off = dirent_at(dp, off, &i, name)) >= 0) {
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
static void put_octets(tryte *dst, word v, word n) {
    for (word i = 0; i < n; i++) {
        word o = v % 256;
        if (o < 0)
            o = o + 256;
        dst[i] = (tryte)o;
        v = (v - o) / 256;
    }
}

word sys_pipe2(void) {
    struct file *f0;
    struct file *f1;
    word r = pipealloc(&f0, &f1);
    if (r < 0)
        return r;
    word fd0 = fdalloc(f0);
    word fd1 = fd0 < 0 ? fd0 : fdalloc(f1);
    tryte out[8];
    put_octets(out, fd0, 4);
    put_octets(out + 4, fd1, 4);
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
    return 0;
}

/* fstat: struct stat of os/interface.md, 32 octets. */
word sys_fstat(void) {
    struct file *f = argfd(0, NULL);
    if (f == NULL)
        return -EBADF;
    tryte st[40];
    memset_t(st, 0, 40);
    if (f->type == FD_PIPE) {
        put_octets(st + 16, S_IFIFO, 4);
        put_octets(st + 20, 1, 4);
    } else {
        struct inode *ip = f->ip;
        word mode = S_IFREG;
        if (ip->type == T_DIR)
            mode = S_IFDIR;
        else if (ip->type == T_DEV)
            mode = S_IFCHR;
        put_octets(st, 1, 8);
        put_octets(st + 8, ip->inum, 8);
        put_octets(st + 16, mode, 4);
        put_octets(st + 20, ip->nlink, 4);
        put_octets(st + 24, ip->size, 8);
        put_octets(st + 32, ip->mtime, 8);
    }
    if (copyout(myproc()->space, arg(1), st, 40) < 0)
        return -EFAULT;
    return 0;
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
    tryte rec[56];
    for (;;) {
        word inum;
        word next = dirent_at(f->ip, f->off, &inum, name);
        if (next == -EIO && done == 0)
            return next;
        if (next < 0)
            break;
        if (inum == 0) {
            f->off = next;
            continue;
        }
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
        iput(ip);
        memset_t(rec, 0, reclen);
        put_octets(rec, inum, 8);
        put_octets(rec + 8, next, 8);
        put_octets(rec + 16, reclen, 2);
        put_octets(rec + 18, dtype, 1);
        for (word i = 0; i < len; i++)
            rec[19 + i] = (tryte)(int)name[i];
        if (copyout(myproc()->space, dst + done, rec, reclen) < 0)
            return -EFAULT;
        done = done + reclen;
        f->off = next;
    }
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
    if (f->ip->major == CONSOLE_MAJOR)
        return consoleioctl(arg(1), arg(2));
    if (f->ip->major == SCREEN_MAJOR)
        return screenioctl(arg(1), arg(2));
    return -ENOTTY;
}
