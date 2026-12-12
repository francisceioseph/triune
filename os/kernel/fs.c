/* fs.c: the file system (ADR-0029), in the style of MINIX's and Unix v6's:
   a superblock, inodes, a map of free blocks, directories that are files
   of entries.

   A block is one page, 2187 trytes. Block 0 is unused and block 1 holds
   the superblock. Metadata is made of words; a file's data holds one
   octet in each tryte. */
#include "kernel.h"

#define FSMAGIC 19372402344       /* the trytes 84, 70, 50: "TF2" */
#define ROOTINO 1
#define IPB 38                    /* inodes per block: 38 × 57 trytes */
#define INODE_TRYTES 57           /* 19 words */
#define DIRENT_TRYTES 27          /* an inode number and 24 octets of name */
#define MAXFILE (NDIRECT + NINDIRECT)

struct dirent_k {
    word inum;
    char name[DIRSIZ];
};

static word sb_size, sb_ninodes, sb_inodestart, sb_bmapstart;
static struct inode itable[NINODE];

void fsinit(void) {
    struct buf *b = bread(1);
    word *w = (word *)b->data;
    if (w[0] != FSMAGIC)
        panic("the disk holds no Triune file system");
    sb_size = w[1];
    sb_ninodes = w[2];
    sb_inodestart = w[3];
    sb_bmapstart = w[4];
    brelse(b);
    for (word i = 0; i < NINODE; i++)
        itable[i].ref = 0;
}

static void bzero_block(word bn) {
    struct buf *b = bread(bn);
    memset_t((tryte *)b->data, 0, PAGE);
    bwrite(b);
    brelse(b);
}

/* A free block, zeroed and marked used, or 0 if the disk is full. The map
   holds one tryte per block: 0 free, 1 used. */
static word balloc(void) {
    for (word base = 0; base < sb_size; base = base + PAGE) {
        struct buf *b = bread(sb_bmapstart + base / PAGE);
        tryte *map = (tryte *)b->data;
        for (word i = 0; i < PAGE && base + i < sb_size; i++) {
            if (map[i] == 0) {
                map[i] = 1;
                bwrite(b);
                brelse(b);
                bzero_block(base + i);
                return base + i;
            }
        }
        brelse(b);
    }
    return 0;
}

static void bfree(word bn) {
    struct buf *b = bread(sb_bmapstart + bn / PAGE);
    tryte *map = (tryte *)b->data;
    map[bn % PAGE] = 0;
    bwrite(b);
    brelse(b);
}

/* The words of inode inum on its disk block, which the caller releases. */
static word *dinode(word inum, struct buf **bp) {
    *bp = bread(sb_inodestart + inum / IPB);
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
    if (empty == NULL)
        panic("iget: no inodes");
    empty->inum = inum;
    empty->ref = 1;
    empty->valid = 0;
    return empty;
}

struct inode *idup(struct inode *ip) {
    ip->ref++;
    return ip;
}

/* Reads the inode from the disk if it is not in memory yet. */
void ilock(struct inode *ip) {
    if (ip->valid)
        return;
    struct buf *b;
    word *d = dinode(ip->inum, &b);
    ip->type = d[0];
    ip->major = d[1];
    ip->minor = d[2];
    ip->nlink = d[3];
    ip->size = d[4];
    for (word i = 0; i <= NDIRECT; i++)
        ip->addrs[i] = d[5 + i];
    ip->mtime = d[6 + NDIRECT];
    brelse(b);
    ip->valid = 1;
    if (ip->type == 0)
        panic("ilock: free inode");
}

void iupdate(struct inode *ip) {
    struct buf *b;
    word *d = dinode(ip->inum, &b);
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
}

/* Drops a reference. The last reference to an inode with no links frees
   it and its blocks. */
void iput(struct inode *ip) {
    if (ip->ref == 1 && ip->valid && ip->nlink == 0) {
        itrunc(ip);
        ip->type = 0;
        iupdate(ip);
        ip->valid = 0;
    }
    ip->ref--;
}

/* A new inode of the given type, or NULL if none is free. */
struct inode *ialloc(word type) {
    for (word inum = 1; inum < sb_ninodes; inum++) {
        struct buf *b;
        word *d = dinode(inum, &b);
        if (d[0] == 0) {
            memset_t((tryte *)d, 0, INODE_TRYTES);
            d[0] = type;
            d[6 + NDIRECT] = now_seconds();
            bwrite(b);
            brelse(b);
            struct inode *ip = iget(inum);
            ip->valid = 0;
            ilock(ip);
            return ip;
        }
        brelse(b);
    }
    return NULL;
}

/* The disk block that holds block bn of the file, allocated if needed; 0
   if the disk is full or bn is past the largest file. */
static word bmap(struct inode *ip, word bn) {
    if (bn < NDIRECT) {
        if (ip->addrs[bn] == 0)
            ip->addrs[bn] = balloc();
        return ip->addrs[bn];
    }
    bn = bn - NDIRECT;
    if (bn >= NINDIRECT)
        return 0;
    if (ip->addrs[NDIRECT] == 0)
        ip->addrs[NDIRECT] = balloc();
    if (ip->addrs[NDIRECT] == 0)
        return 0;
    struct buf *b = bread(ip->addrs[NDIRECT]);
    word *a = (word *)b->data;
    word addr = a[bn];
    if (addr == 0) {
        addr = balloc();
        a[bn] = addr;
        bwrite(b);
    }
    brelse(b);
    return addr;
}

/* Frees the blocks of ip from block n on: with n = 0, all of them. */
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
        if (first == 0) {
            bfree(ip->addrs[NDIRECT]);
            ip->addrs[NDIRECT] = 0;
        }
    }
}

void itrunc(struct inode *ip) {
    ifree_from(ip, 0);
    ip->size = 0;
    ip->mtime = now_seconds();
    iupdate(ip);
}

/* Makes the file ip size trytes long: frees the blocks past the end, or
   adds zeros. Returns 0, or −errno. */
word itruncate(struct inode *ip, word size) {
    if (size < 0)
        return -EINVAL;
    if (size > MAXFILE * PAGE)
        return -EFBIG;
    if (size <= ip->size) {
        ifree_from(ip, (size + PAGE - 1) / PAGE);
        ip->size = size;
        ip->mtime = now_seconds();
        iupdate(ip);
        return 0;
    }
    tryte zero[243];
    memset_t(zero, 0, 243);
    while (ip->size < size) {
        word m = size - ip->size;
        if (m > 243)
            m = 243;
        word r = writei(ip, 0, (word)zero, ip->size, m);
        if (r < 0)
            return r;
    }
    return 0;
}

/* Reads n trytes from offset off to dst, an address in the current
   process if user is 1, else in the kernel. Returns the number read, or
   −EFAULT. */
word readi(struct inode *ip, word user, word dst, word off, word n) {
    if (off > ip->size || n < 0)
        return 0;
    if (off + n > ip->size)
        n = ip->size - off;
    word done = 0;
    while (done < n) {
        word bn = bmap(ip, off / PAGE);
        if (bn == 0)
            break;
        struct buf *b = bread(bn);
        word m = PAGE - off % PAGE;
        if (m > n - done)
            m = n - done;
        tryte *src = (tryte *)(b->data + off % PAGE);
        if (user) {
            if (copyout(myproc()->root, dst, src, m) < 0) {
                brelse(b);
                return -EFAULT;
            }
        } else {
            memmove_t((tryte *)dst, src, m);
        }
        brelse(b);
        done = done + m;
        off = off + m;
        dst = dst + m;
    }
    return done;
}

/* Writes n trytes from src at offset off, growing the file. Data from a
   process must be octets. Returns the number written, or −errno. */
word writei(struct inode *ip, word user, word src, word off, word n) {
    if (off > ip->size || n < 0)
        return -EINVAL;
    if (off + n > MAXFILE * PAGE)
        return -EFBIG;
    tryte chunk[243];
    word done = 0;
    while (done < n) {
        word bn = bmap(ip, off / PAGE);
        if (bn == 0)
            break;
        struct buf *b = bread(bn);
        word m = PAGE - off % PAGE;
        if (m > n - done)
            m = n - done;
        if (m > 243)
            m = 243;
        tryte *dst = (tryte *)(b->data + off % PAGE);
        if (user) {
            if (copyin(myproc()->root, chunk, src, m) < 0) {
                brelse(b);
                return done > 0 ? done : -EFAULT;
            }
            for (word i = 0; i < m; i++) {
                if (chunk[i] < 0 || chunk[i] > 255) {
                    brelse(b);
                    return done > 0 ? done : -EINVAL;
                }
            }
            memmove_t(dst, chunk, m);
        } else {
            memmove_t(dst, (tryte *)src, m);
        }
        bwrite(b);
        brelse(b);
        done = done + m;
        off = off + m;
        src = src + m;
        if (off > ip->size)
            ip->size = off;
    }
    if (done > 0)
        ip->mtime = now_seconds();
    iupdate(ip);
    if (done == 0 && n > 0)
        return -ENOSPC;
    return done;
}

static word namecmp(const char *a, const char *b) {
    return strncmp_k(a, b, DIRSIZ);
}

/* Looks name up in directory dp. Returns its inode and, if poff is not
   NULL, the entry's offset; or NULL. */
struct inode *dirlookup(struct inode *dp, const char *name, word *poff) {
    struct dirent_k de;
    for (word off = 0; off < dp->size; off = off + DIRENT_TRYTES) {
        readi(dp, 0, (word)&de, off, DIRENT_TRYTES);
        if (de.inum == 0)
            continue;
        if (namecmp(name, de.name) == 0) {
            if (poff != NULL)
                *poff = off;
            return iget(de.inum);
        }
    }
    return NULL;
}

/* Adds the entry (name, inum) to directory dp. Returns 0, or −errno. */
word dirlink(struct inode *dp, const char *name, word inum) {
    struct inode *ip = dirlookup(dp, name, NULL);
    if (ip != NULL) {
        iput(ip);
        return -EEXIST;
    }
    struct dirent_k de;
    word off;
    for (off = 0; off < dp->size; off = off + DIRENT_TRYTES) {
        readi(dp, 0, (word)&de, off, DIRENT_TRYTES);
        if (de.inum == 0)
            break;
    }
    strncpy_k(de.name, name, DIRSIZ);
    de.inum = inum;
    if (writei(dp, 0, (word)&de, off, DIRENT_TRYTES) != DIRENT_TRYTES)
        return -ENOSPC;
    return 0;
}

/* Writes the entry (name, inum) at offset off of directory dp, over the
   one there. Returns 0, or −errno. */
word dirset(struct inode *dp, word off, const char *name, word inum) {
    struct dirent_k de;
    memset_t((tryte *)&de, 0, DIRENT_TRYTES);
    strncpy_k(de.name, name, DIRSIZ);
    de.inum = inum;
    if (writei(dp, 0, (word)&de, off, DIRENT_TRYTES) != DIRENT_TRYTES)
        return -ENOSPC;
    return 0;
}

/* The entry at offset off: its inode number (0 for a free slot) and name,
   with a 0 after it. Returns the offset of the next entry, or −1 at the end. */
word dirent_at(struct inode *dp, word off, word *inum, char *name) {
    if (off >= dp->size)
        return -1;
    struct dirent_k de;
    readi(dp, 0, (word)&de, off, DIRENT_TRYTES);
    *inum = de.inum;
    for (word i = 0; i < DIRSIZ; i++)
        name[i] = de.name[i];
    name[DIRSIZ] = 0;
    return off + DIRENT_TRYTES;
}

/* Copies the next element of path to name and returns what follows it, or
   NULL when there is none. */
static const char *skipelem(const char *path, char *name) {
    while (*path == '/')
        path++;
    if (*path == 0)
        return NULL;
    const char *s = path;
    while (*path != '/' && *path != 0)
        path++;
    word len = (word)(path - s);
    if (len > DIRSIZ)
        len = DIRSIZ;
    for (word i = 0; i < len; i++)
        name[i] = s[i];
    if (len < DIRSIZ)
        name[len] = 0;
    while (*path == '/')
        path++;
    return path;
}

/* Walks path. With parent, stops one element early and puts the last
   element in name. */
static struct inode *namex(const char *path, word parent, char *name) {
    struct inode *ip;
    if (*path == '/') {
        ip = iget(ROOTINO);
    } else {
        ip = idup(myproc()->cwd);
    }
    while ((path = skipelem(path, name)) != NULL) {
        ilock(ip);
        if (ip->type != T_DIR) {
            iput(ip);
            return NULL;
        }
        if (parent && *path == 0)
            return ip;
        struct inode *next = dirlookup(ip, name, NULL);
        iput(ip);
        if (next == NULL)
            return NULL;
        ip = next;
    }
    if (parent) {
        iput(ip);
        return NULL;
    }
    ilock(ip);
    return ip;
}

struct inode *namei(const char *path) {
    char name[DIRSIZ + 1];
    return namex(path, 0, name);
}

struct inode *nameiparent(const char *path, char *name) {
    return namex(path, 1, name);
}
