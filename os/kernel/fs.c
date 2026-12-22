/* fs.c: the file system (ADR-0029), in the style of MINIX's and Unix v6's:
   a superblock, inodes, a map of free blocks, directories that are files
   of entries.

   A block is one page, 2187 trytes. Block 0 is unused and block 1 holds
   the superblock. Blocks change only between begin_op and end_op, through
   the journal (ADR-0084). Metadata is made of words; a file's data holds one
   octet in each tryte. */
#include "kernel.h"

#define FSMAGIC 20147243322       /* the trytes 84, 70, 52: "TF4" */
#define IPB 38                    /* inodes per block: 38 × 57 trytes */
#define INODE_TRYTES 57           /* 19 words */
#define NMAP 9                    /* blocks of the map: a call may change them all */
#define DIRENT_TRYTES 27          /* an inode number and 24 octets of name */

struct dirent_k {
    word inum;
    char name[DIRSIZ];
};

static word *dinode(word inum, struct buf **bp);

static word sb_size, sb_ninodes, sb_inodestart, sb_bmapstart;
static struct inode itable[NINODE];

/* Frees the inodes that no entry names: files that were removed while a
   program had them open, when the machine stopped. */
static void reclaim(void) {
    for (word first = 0; first < sb_ninodes; first = first + IPB) {
        struct buf *b = bread(sb_inodestart + first / IPB);
        if (b == NULL)
            continue;
        const word *d = (const word *)b->data;
        for (word i = first; i < first + IPB && i < sb_ninodes; i++) {
            if (d[0] != 0 && d[3] == 0) {
                struct inode *ip = iget(i);
                ilock(ip);
                iput(ip);
            }
            d = d + INODE_TRYTES / 3;
        }
        brelse(b);
    }
}

void fsinit(void) {
    struct buf *b = bread(1);
    if (b == NULL)
        panic("cannot read the disk");
    word *w = (word *)b->data;
    if (w[0] != FSMAGIC)
        panic("the disk holds no Triune file system");
    sb_size = w[1];
    sb_ninodes = w[2];
    sb_inodestart = w[3];
    sb_bmapstart = w[4];
    word logstart = w[6];
    brelse(b);
    if (sb_size > disk_blocks() || sb_size > NMAP * PAGE)
        panic("the file system does not fit its disk or the journal");
    loginit(logstart, sb_size);
    for (word i = 0; i < NINODE; i++)
        itable[i].ref = 0;
    reclaim();
}

/* Fills block bn with zeros. Returns 0, or −EIO. */
static word bzero_block(word bn) {
    struct buf *b = bread(bn);
    if (b == NULL)
        return -EIO;
    memset_t((tryte *)b->data, 0, PAGE);
    bwrite(b);
    brelse(b);
    return 0;
}

/* A free block, zeroed and marked used; 0 if the disk is full, or −EIO.
   The map holds one tryte per block: 0 free, 1 used. */
static word balloc(void) {
    for (word base = 0; base < sb_size; base = base + PAGE) {
        struct buf *b = bread(sb_bmapstart + base / PAGE);
        if (b == NULL)
            return -EIO;
        tryte *map = (tryte *)b->data;
        for (word i = 0; i < PAGE && base + i < sb_size; i++) {
            if (map[i] == 0) {
                word r = bzero_block(base + i);
                if (r == 0) {
                    map[i] = 1;
                    bwrite(b);
                }
                brelse(b);
                return r < 0 ? r : base + i;
            }
        }
        brelse(b);
    }
    return 0;
}

/* Marks block bn free. A block that cannot be marked stays used: lost, but
   never given to two files. */
static void bfree(word bn) {
    if (bn <= 0 || bn >= sb_size)
        return;
    struct buf *b = bread(sb_bmapstart + bn / PAGE);
    if (b == NULL)
        return;
    tryte *map = (tryte *)b->data;
    map[bn % PAGE] = 0;
    bwrite(b);
    brelse(b);
}

/* The words of inode inum on its disk block, which the caller releases;
   NULL if the disk cannot read it. */
static word *dinode(word inum, struct buf **bp) {
    *bp = inum > 0 && inum < sb_ninodes ? bread(sb_inodestart + inum / IPB) : NULL;
    if (*bp == NULL)
        return NULL;
    return (word *)((*bp)->data + (inum % IPB) * INODE_TRYTES);
}

struct inode *iget(word inum) {
    struct inode *empty = NULL;
    for (word i = 0; i < NINODE; i++) {
        struct inode *ip = &itable[i];
        if (ip->ref > 0 && ip->inum == inum) {
            ip->ref++;
            return ip;
        }
        if (empty == NULL && ip->ref == 0)
            empty = ip;
    }
    /* A bug of the kernel: see NINODE. */
    if (empty == NULL)
        panic("iget: no inodes");
    empty->inum = inum;
    empty->ref = 1;
    empty->valid = 0;
    empty->mapped = NULL;
    return empty;
}

struct inode *idup(struct inode *ip) {
    ip->ref++;
    return ip;
}

/* Reads the inode from the disk if it is not in memory yet. Returns 0, or
   −EIO if it cannot be read or is free, which no entry should name. */
word ilock(struct inode *ip) {
    if (ip->valid)
        return 0;
    struct buf *b;
    word *d = dinode(ip->inum, &b);
    if (d == NULL)
        return -EIO;
    ip->type = d[0];
    ip->major = d[1];
    ip->minor = d[2];
    ip->nlink = d[3];
    ip->size = d[4];
    for (word i = 0; i <= NDIRECT; i++)
        ip->addrs[i] = d[5 + i];
    ip->mtime = d[6 + NDIRECT];
    brelse(b);
    if (ip->type == 0)
        return -EIO;
    ip->valid = 1;
    return 0;
}

/* Writes the inode to the disk. Returns 0, or −EIO. */
word iupdate(struct inode *ip) {
    struct buf *b;
    word *d = dinode(ip->inum, &b);
    if (d == NULL)
        return -EIO;
    d[0] = ip->type;
    d[1] = ip->major;
    d[2] = ip->minor;
    d[3] = ip->nlink;
    d[4] = ip->size;
    for (word i = 0; i <= NDIRECT; i++)
        d[5 + i] = ip->addrs[i];
    d[6 + NDIRECT] = ip->mtime;
    bwrite(b);
    brelse(b);
    return 0;
}

/* Drops a reference. The last reference to an inode with no links frees
   it and its blocks; if the disk lets nothing change, the next start of the
   machine does. */
void iput(struct inode *ip) {
    if (ip->ref == 1 && ip->valid && ip->nlink == 0) {
        if (begin_op() == 0) {
            itrunc(ip);
            ip->type = 0;
            iupdate(ip);
            end_op();
        }
        ip->valid = 0;
    }
    ip->ref--;
}

/* A new inode of the given type; or NULL, with −ENOSPC in *err if none is
   free, or −EIO. */
struct inode *ialloc(word type, word *err) {
    for (word inum = 1; inum < sb_ninodes; inum++) {
        struct buf *b;
        word *d = dinode(inum, &b);
        if (d == NULL) {
            *err = -EIO;
            return NULL;
        }
        if (d[0] == 0) {
            memset_t((tryte *)d, 0, INODE_TRYTES);
            d[0] = type;
            d[6 + NDIRECT] = now_seconds();
            bwrite(b);
            brelse(b);
            struct inode *ip = iget(inum);
            ip->valid = 0;
            word r = ilock(ip);
            if (r < 0) {
                iput(ip);
                *err = r;
                return NULL;
            }
            return ip;
        }
        brelse(b);
    }
    *err = -ENOSPC;
    return NULL;
}

/* The disk block that holds block bn of the file, or −EIO. If the file has
   none there, a hole (ADR-0078): 0 without alloc; with it, a new block, or
   0 if the disk is full. */
static word bmap(struct inode *ip, word bn, word alloc) {
    if (bn < NDIRECT) {
        if (ip->addrs[bn] == 0 && alloc) {
            word a = balloc();
            if (a <= 0)
                return a;
            ip->addrs[bn] = a;
        }
        return ip->addrs[bn];
    }
    bn = bn - NDIRECT;
    if (bn >= NINDIRECT)
        return 0;
    if (ip->addrs[NDIRECT] == 0) {
        if (!alloc)
            return 0;
        word a = balloc();
        if (a <= 0)
            return a;
        ip->addrs[NDIRECT] = a;
    }
    struct buf *b = bread(ip->addrs[NDIRECT]);
    if (b == NULL)
        return -EIO;
    word *a = (word *)b->data;
    word addr = a[bn];
    if (addr == 0 && alloc) {
        addr = balloc();
        if (addr > 0) {
            a[bn] = addr;
            bwrite(b);
        }
    }
    brelse(b);
    return addr;
}

/* Frees the blocks of ip from block n on: with n = 0, all of them. If the
   indirect block cannot be read, the blocks it names stay used. */
static void ifree_from(struct inode *ip, word n) {
    for (word i = n; i < NDIRECT; i++) {
        if (ip->addrs[i] != 0) {
            bfree(ip->addrs[i]);
            ip->addrs[i] = 0;
        }
    }
    if (ip->addrs[NDIRECT] != 0) {
        word first = n > NDIRECT ? n - NDIRECT : 0;
        struct buf *b = bread(ip->addrs[NDIRECT]);
        if (b != NULL) {
            word *a = (word *)b->data;
            word changed = 0;
            for (word i = first; i < NINDIRECT; i++) {
                if (a[i] != 0) {
                    bfree(a[i]);
                    a[i] = 0;
                    changed = 1;
                }
            }
            if (changed && first > 0)
                bwrite(b);
            brelse(b);
        }
        if (first == 0) {
            bfree(ip->addrs[NDIRECT]);
            ip->addrs[NDIRECT] = 0;
        }
    }
}

void itrunc(struct inode *ip) {
    object_forget(ip->inum);
    object_truncate(ip, 0);
    ifree_from(ip, 0);
    ip->size = 0;
    ip->mtime = now_seconds();
    iupdate(ip);
}

/* Before a file grows past its end without writing what is between, zeros
   the rest of its last block: a file that was made shorter left its old
   data there. Returns 0, or −EIO. */
static word zero_tail(struct inode *ip) {
    word at = ip->size % PAGE;
    if (at == 0)
        return 0;
    word held = object_at(ip, ip->size / PAGE);
    if (held != 0)
        memset_t((tryte *)(held + at), 0, PAGE - at);
    word bn = bmap(ip, ip->size / PAGE, 0);
    if (bn <= 0)
        return bn;
    struct buf *b = bread(bn);
    if (b == NULL)
        return -EIO;
    memset_t((tryte *)(b->data + at), 0, PAGE - at);
    bwrite(b);
    brelse(b);
    return 0;
}

/* Makes the file ip size trytes long: frees the blocks past the end, or
   adds a hole, which reads as zeros. Returns 0, or −errno. */
word itruncate(struct inode *ip, word size) {
    if (size < 0)
        return -EINVAL;
    if (size > MAXFILE * PAGE)
        return -EFBIG;
    if (size <= ip->size) {
        object_truncate(ip, size);
        ifree_from(ip, (size + PAGE - 1) / PAGE);
    } else {
        word r = zero_tail(ip);
        if (r < 0)
            return r;
    }
    ip->size = size;
    ip->mtime = now_seconds();
    return iupdate(ip);
}

/* What a hole reads as. */
static tryte zeros[PAGE];

/* Reads n trytes from offset off to dst, an address in the current
   process if user is 1, else in the kernel. Returns the number read, or,
   if there is none, −EFAULT or −EIO. */
word readi(struct inode *ip, word user, word dst, word off, word n) {
    if (off > ip->size || n < 0)
        return 0;
    if (off + n > ip->size)
        n = ip->size - off;
    word done = 0;
    while (done < n) {
        word held = object_at(ip, off / PAGE);
        word bn = held != 0 ? 0 : bmap(ip, off / PAGE, 0);
        struct buf *b = bn > 0 ? bread(bn) : NULL;
        if (bn != 0 && b == NULL)
            return done > 0 ? done : -EIO;
        word m = PAGE - off % PAGE;
        if (m > n - done)
            m = n - done;
        tryte *src = b != NULL ? (tryte *)(b->data + off % PAGE)
                     : held != 0 ? (tryte *)(held + off % PAGE) : zeros;
        if (user) {
            if (copyout(myproc()->space, dst, src, m) < 0) {
                if (b != NULL)
                    brelse(b);
                return done > 0 ? done : -EFAULT;
            }
        } else {
            memmove_t((tryte *)dst, src, m);
        }
        if (b != NULL)
            brelse(b);
        done = done + m;
        off = off + m;
        dst = dst + m;
    }
    return done;
}

/* Writes n trytes from src at offset off, growing the file; between its end
   and off, if off is past it, is a hole. Data from a process must be octets.
   Inside begin_op and end_op, n must end within OPDATA blocks. Returns the
   number written, or, if there is none, −errno. */
word writei(struct inode *ip, word user, word src, word off, word n) {
    if (n < 0)
        return -EINVAL;
    if (n == 0)
        return 0;
    if (off >= MAXFILE * PAGE)
        return -EFBIG;
    if (n > MAXFILE * PAGE - off)
        n = MAXFILE * PAGE - off;
    tryte chunk[243];
    word done = 0;
    word err = off > ip->size ? zero_tail(ip) : 0;
    while (done < n && err == 0) {
        word bn = bmap(ip, off / PAGE, 1);
        if (bn <= 0) {
            err = bn == 0 ? -ENOSPC : bn;
            break;
        }
        struct buf *b = bread(bn);
        if (b == NULL) {
            err = -EIO;
            break;
        }
        word m = PAGE - off % PAGE;
        if (m > n - done)
            m = n - done;
        if (m > 243)
            m = 243;
        tryte *dst = (tryte *)(b->data + off % PAGE);
        if (user) {
            if (copyin(myproc()->space, chunk, src, m) < 0)
                err = -EFAULT;
            else
                for (word i = 0; i < m; i++) {
                    if (chunk[i] < 0 || chunk[i] > 255) {
                        err = -EINVAL;
                        break;
                    }
                }
            if (err == 0)
                memmove_t(dst, chunk, m);
        } else {
            memmove_t(dst, (tryte *)src, m);
        }
        word held = err == 0 ? object_at(ip, off / PAGE) : 0;
        if (held != 0)
            memmove_t((tryte *)(held + off % PAGE), dst, m);
        if (err == 0)
            bwrite(b);
        brelse(b);
        if (err != 0)
            break;
        done = done + m;
        off = off + m;
        src = src + m;
        if (off > ip->size)
            ip->size = off;
    }
    if (done > 0)
        ip->mtime = now_seconds();
    /* An error may leave a new block past the end of the file. */
    if (err != 0)
        ifree_from(ip, (ip->size + PAGE - 1) / PAGE);
    word r = iupdate(ip);
    if (r < 0)
        return r;
    return done > 0 ? done : err;
}

/* Gives page k of the file a block, if it is a hole. Returns 0, or −errno. */
word iblock(struct inode *ip, word k) {
    word bn = bmap(ip, k, 0);
    if (bn != 0)
        return bn < 0 ? bn : 0;
    if (begin_op() < 0)
        return -EIO;
    bn = bmap(ip, k, 1);
    /* An error may leave an indirect block, which the inode must name. */
    word r = iupdate(ip);
    end_op();
    return bn == 0 ? -ENOSPC : bn < 0 ? bn : r;
}

/* Writes the first n trytes of page, which must be octets, to the block of
   page k, if they differ from what it holds. Returns 0, or −errno. */
word iwriteback(struct inode *ip, word k, const tryte *page, word n) {
    word bn = bmap(ip, k, 0);
    if (bn <= 0)
        return bn;                /* a hole: nothing wrote to the page */
    struct buf *b = bread(bn);
    if (b == NULL)
        return -EIO;
    const tryte *old = (const tryte *)b->data;
    word i = 0;
    while (i < n && page[i] == old[i])
        i++;
    word r = 0;
    word differ = (word)(i < n);
    for (; i < n && r == 0; i++) {
        if (page[i] < 0 || page[i] > 255)
            r = -EINVAL;
    }
    if (r == 0 && differ)
        r = begin_op();
    if (r == 0 && differ) {
        memmove_t((tryte *)b->data, page, n);
        bwrite(b);
        ip->mtime = now_seconds();
        r = iupdate(ip);
        end_op();
    }
    brelse(b);
    return r;
}

static word namecmp(const char *a, const char *b) {
    return strncmp_k(a, b, DIRSIZ);
}

/* Reads the entry at offset off of directory dp. Returns 0, or −EIO. */
static word direntry(struct inode *dp, word off, struct dirent_k *de) {
    return readi(dp, 0, (word)de, off, DIRENT_TRYTES) == DIRENT_TRYTES ? 0 : -EIO;
}

/* Looks name up in directory dp. Returns its inode, read from the disk,
   and, if poff is not NULL, the entry's offset; or NULL, with −ENOENT or
   −EIO in *err. */
struct inode *dirlookup(struct inode *dp, const char *name, word *poff, word *err) {
    struct dirent_k de;
    for (word off = 0; off < dp->size; off = off + DIRENT_TRYTES) {
        if (readi(dp, 0, (word)&de, off, DIRENT_TRYTES) != DIRENT_TRYTES) {
            *err = -EIO;
            return NULL;
        }
        if (de.inum == 0)
            continue;
        if (namecmp(name, de.name) == 0) {
            if (poff != NULL)
                *poff = off;
            struct inode *ip = iget(de.inum);
            if (ilock(ip) < 0) {
                iput(ip);
                *err = -EIO;
                return NULL;
            }
            return ip;
        }
    }
    *err = -ENOENT;
    return NULL;
}

/* Writes the entry (name, inum) at offset off of directory dp, over the
   one there. Returns 0, or −errno. */
word dirset(struct inode *dp, word off, const char *name, word inum) {
    struct dirent_k de;
    memset_t((tryte *)&de, 0, DIRENT_TRYTES);
    strncpy_k(de.name, name, DIRSIZ);
    de.inum = inum;
    word r = writei(dp, 0, (word)&de, off, DIRENT_TRYTES);
    if (r < 0)
        return r;
    return r == DIRENT_TRYTES ? 0 : -ENOSPC;
}

/* Adds the entry (name, inum) to directory dp. Returns 0, or −errno. */
word dirlink(struct inode *dp, const char *name, word inum) {
    word err;
    struct inode *ip = dirlookup(dp, name, NULL, &err);
    if (ip != NULL) {
        iput(ip);
        return -EEXIST;
    }
    if (err != -ENOENT)
        return err;
    struct dirent_k de;
    word off;
    for (off = 0; off < dp->size; off = off + DIRENT_TRYTES) {
        if (direntry(dp, off, &de) < 0)
            return -EIO;
        if (de.inum == 0)
            break;
    }
    return dirset(dp, off, name, inum);
}

/* The entry at offset off: its inode number (0 for a free slot) and name,
   with a 0 after it. Returns the offset of the next entry, −1 at the end,
   or −EIO. */
word dirent_at(struct inode *dp, word off, word *inum, char *name) {
    if (off >= dp->size)
        return -1;
    struct dirent_k de;
    if (direntry(dp, off, &de) < 0)
        return -EIO;
    *inum = de.inum;
    for (word i = 0; i < DIRSIZ; i++)
        name[i] = de.name[i];
    name[DIRSIZ] = 0;
    return off + DIRENT_TRYTES;
}

/* Copies the next element of path to name, its length to *len, and returns
   what follows it, or NULL when there is none. A length past DIRSIZ says
   that the name was cut. */
static const char *skipelem(const char *path, char *name, word *len) {
    while (*path == '/')
        path++;
    if (*path == 0)
        return NULL;
    const char *s = path;
    while (*path != '/' && *path != 0)
        path++;
    word n = (word)(path - s);
    *len = n;
    if (n > DIRSIZ)
        n = DIRSIZ;
    for (word i = 0; i < n; i++)
        name[i] = s[i];
    if (n < DIRSIZ)
        name[n] = 0;
    while (*path == '/')
        path++;
    return path;
}

/* Walks path. With parent, stops one element early and puts the last
   element in name. Returns NULL, with −errno in *err, if it cannot. */
static struct inode *namex(const char *path, word parent, char *name, word *err) {
    struct inode *ip;
    if (*path == '/') {
        ip = iget(ROOTINO);
    } else {
        ip = idup(myproc()->cwd);
    }
    *err = ilock(ip);
    word len = 0;
    word slash = 0;               /* whether a '/' follows the last element */
    while (*err == 0) {
        const char *rest = skipelem(path, name, &len);
        if (rest == NULL)
            break;
        slash = (word)(rest[-1] == '/');
        path = rest;
        if (ip->type != T_DIR)
            *err = -ENOTDIR;
        else if (len > DIRSIZ)
            *err = -ENAMETOOLONG;
        else if (parent && *path == 0) {
            /* Nothing can be added to a directory that was removed. */
            if (ip->nlink > 0)
                return ip;
            *err = -ENOENT;
        } else {
            struct inode *next = dirlookup(ip, name, NULL, err);
            if (next != NULL) {
                iput(ip);
                ip = next;
            }
        }
    }
    if (*err == 0 && parent)
        *err = -ENOENT;           /* a path with no element, such as "/" */
    if (*err == 0 && slash && ip->type != T_DIR)
        *err = -ENOTDIR;
    if (*err != 0) {
        iput(ip);
        return NULL;
    }
    return ip;
}

struct inode *namei(const char *path, word *err) {
    char name[DIRSIZ + 1];
    return namex(path, 0, name, err);
}

struct inode *nameiparent(const char *path, char *name, word *err) {
    return namex(path, 1, name, err);
}
