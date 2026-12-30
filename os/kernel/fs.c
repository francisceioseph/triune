/* fs.c: the file system (ADR-0029), in the style of MINIX's and Unix v6's:
   a superblock, inodes, a map of free blocks, directories that are blocks
   of records, and symbolic links (ADR-0085).

   A block is one page, 2187 trytes. Block 0 is unused and block 1 holds
   the superblock. Blocks change only between begin_op and end_op, through
   the journal (ADR-0084). Metadata is made of words; a file's data holds one
   octet in each tryte. */
#include "kernel.h"

#define FSMAGIC 20534663811       /* the trytes 84, 70, 53: "TF5" */
#define IPB 29                    /* inodes per block: 29 × 75 trytes */
#define INODE_TRYTES 75           /* 25 words */
#define I_ADDRS 11                /* the word of an inode where addrs begins */
#define DAY 86400                 /* seconds */
#define MAXLINKS 8                /* symbolic links that a path may go through */
#define NMAP 9                    /* blocks of the map: a call may change them all */

/* A record of a directory (ADR-0085): the inode number, 0 if no name uses the
   record; its length; the length of the name; and the name. The records of a
   block fill it. */
struct record {
    word inum;
    tryte len, n, zero;
    char name[1];
};
#define RECORD 6                  /* trytes before the name */

static word *dinode(word inum, struct buf **bp);

static word sb_size, sb_ninodes, sb_inodestart, sb_bmapstart;
static struct inode itable[NINODE];
/* Those in use, in a list for each remainder of the number; and the others. */
#define NLIST 27
static struct inode *used[NLIST], *unused;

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
    for (word i = 0; i < NINODE; i++) {
        itable[i].ref = 0;
        itable[i].next = unused;
        unused = &itable[i];
    }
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

static word full_below; /* every block below it is used: where to look for a free one */

/* The first free block, zeroed and marked used; 0 if the disk is full, or −EIO.
   The map holds one tryte per block: 0 free, 1 used. */
static word balloc(void) {
    word from = full_below % PAGE;
    for (word base = full_below - from; base < sb_size; base = base + PAGE) {
        struct buf *b = bread(sb_bmapstart + base / PAGE);
        if (b == NULL)
            return -EIO;
        tryte *map = (tryte *)b->data;
        for (word i = from; i < PAGE && base + i < sb_size; i++) {
            if (map[i] == 0) {
                word r = bzero_block(base + i);
                if (r == 0) {
                    map[i] = 1;
                    bwrite(b);
                    full_below = base + i + 1;
                }
                brelse(b);
                return r < 0 ? r : base + i;
            }
        }
        brelse(b);
        from = 0;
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
    if (bn < full_below)
        full_below = bn;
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
    struct inode **list = &used[inum % NLIST];
    for (struct inode *ip = *list; ip != NULL; ip = ip->next) {
        if (ip->inum == inum) {
            ip->ref++;
            return ip;
        }
    }
    struct inode *empty = unused;
    /* A bug of the kernel: see NINODE. */
    if (empty == NULL)
        panic("iget: no inodes");
    unused = empty->next;
    empty->next = *list;
    *list = empty;
    empty->inum = inum;
    empty->ref = 1;
    empty->valid = 0;
    empty->mapped = NULL;
    empty->fifo = NULL;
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
    ip->mode = d[5];
    ip->uid = d[6];
    ip->gid = d[7];
    ip->atime = d[8];
    ip->mtime = d[9];
    ip->ctime = d[10];
    for (word i = 0; i < NDIRECT + 2; i++)
        ip->addrs[i] = d[I_ADDRS + i];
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
    d[5] = ip->mode;
    d[6] = ip->uid;
    d[7] = ip->gid;
    d[8] = ip->atime;
    d[9] = ip->mtime;
    d[10] = ip->ctime;
    for (word i = 0; i < NDIRECT + 2; i++)
        d[I_ADDRS + i] = ip->addrs[i];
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
    if (ip->ref == 0) {
        struct inode **at = &used[ip->inum % NLIST];
        while (*at != ip)
            at = &(*at)->next;
        *at = ip->next;
        ip->next = unused;
        unused = ip;
    }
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
            d[8] = now_seconds();
            d[9] = d[8];
            d[10] = d[8];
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

/* The entry i of the block of numbers *at, which is made if it is not there
   and alloc is 1; and with alloc 1 the block that the entry names too. What is
   made is written to *at. Returns the entry: 0 if there is none, or the disk is
   full; or −EIO. */
static word through(word *at, word i, word alloc) {
    if (*at == 0) {
        word made = alloc ? balloc() : 0;
        if (made <= 0)
            return made;
        *at = made;
    }
    struct buf *b = bread(*at);
    if (b == NULL)
        return -EIO;
    word *a = (word *)b->data;
    word addr = a[i];
    if (addr == 0 && alloc) {
        addr = balloc();
        if (addr > 0) {
            a[i] = addr;
            bwrite(b);
        }
    }
    brelse(b);
    return addr;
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
    if (bn < NINDIRECT)
        return through(&ip->addrs[NDIRECT], bn, alloc);
    bn = bn - NINDIRECT;
    if (bn >= NINDIRECT * NINDIRECT)
        return 0;
    word middle = through(&ip->addrs[NDIRECT + 1], bn / NINDIRECT, alloc);
    if (middle <= 0)
        return middle;
    return through(&middle, bn % NINDIRECT, alloc);
}

/* Frees the blocks that the block of numbers *at names, from the file's block
   n on, where the first that it names is block first, each number standing for
   span blocks; and it too, if none is left. If it cannot be read, what it names
   stays used. */
static void free_numbers(word *at, word first, word span, word n) {
    if (*at == 0 || n >= first + NINDIRECT * span)
        return;
    struct buf *b = bread(*at);
    if (b != NULL) {
        word *a = (word *)b->data;
        word changed = 0;
        for (word i = n > first ? (n - first) / span : 0; i < NINDIRECT; i++) {
            if (a[i] == 0)
                continue;
            word old = a[i];
            if (span > 1)
                free_numbers(&a[i], first + i * span, 1, n);
            else {
                bfree(a[i]);
                a[i] = 0;
            }
            if (a[i] != old)
                changed = 1;
        }
        if (changed && n > first)
            bwrite(b);
        brelse(b);
    }
    if (n <= first) {
        bfree(*at);
        *at = 0;
    }
}

/* Frees the blocks of ip from block n on: with n = 0, all of them. */
static void ifree_from(struct inode *ip, word n) {
    for (word i = n; i < NDIRECT; i++) {
        if (ip->addrs[i] != 0) {
            bfree(ip->addrs[i]);
            ip->addrs[i] = 0;
        }
    }
    free_numbers(&ip->addrs[NDIRECT], NDIRECT, 1, n);
    free_numbers(&ip->addrs[NDIRECT + 1], NDIRECT + NINDIRECT, NINDIRECT, n);
}

/* The data of ip changes now. */
static void changed_now(struct inode *ip) {
    ip->mtime = now_seconds();
    ip->ctime = ip->mtime;
}

/* The data of ip was read now. The disk hears of it if the file changed since
   it was last read, or a day has gone by (ADR-0085). */
void iread(struct inode *ip) {
    word t = now_seconds();
    if (t == ip->atime || (ip->atime > ip->mtime && ip->atime > ip->ctime && t - ip->atime < DAY))
        return;
    if (begin_op() < 0)
        return;
    ip->atime = t;
    iupdate(ip);
    end_op();
}

void itrunc(struct inode *ip) {
    object_forget(ip->inum);
    object_truncate(ip, 0);
    ifree_from(ip, 0);
    ip->size = 0;
    changed_now(ip);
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
    changed_now(ip);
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
        changed_now(ip);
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
    word r = i < n ? begin_op() : 0;
    if (i == n || r < 0) {
        brelse(b);
        return r;
    }
    /* From here on nothing waits for the disk, so that no program changes the
       page between the check and the copy. */
    for (; i < n && r == 0; i++) {
        if (page[i] < 0 || page[i] > 255)
            r = -EINVAL;
    }
    if (r == 0) {
        memmove_t((tryte *)b->data, page, n);
        bwrite(b);
        changed_now(ip);
        r = iupdate(ip);
    }
    end_op();
    brelse(b);
    return r;
}

/* Block k of directory dp, held; or NULL, with −EIO in *err. */
static struct buf *dirblock(struct inode *dp, word k, word *err) {
    word bn = bmap(dp, k, 0);
    struct buf *b = bn > 0 ? bread(bn) : NULL;
    if (b == NULL)
        *err = -EIO;
    return b;
}

/* The record at offset at of a block; NULL if none can be there, which only a
   damaged disk holds. */
static struct record *record_at(struct buf *b, word at) {
    struct record *r = (struct record *)(b->data + at);
    if (at > PAGE - RECORD || r->len < RECORD || r->len % 3 != 0 || at + r->len > PAGE
        || r->n < 0 || RECORD + r->n > r->len)
        return NULL;
    return r;
}

/* The trytes that a record for a name of n octets needs. */
static word needed(word n) {
    return (RECORD + n + 2) / 3 * 3;
}

/* Whether record r is that of the name of n octets. */
static word is_named(const struct record *r, const char *name, word n) {
    if (r->inum == 0 || r->n != n)
        return 0;
    for (word i = 0; i < n; i++) {
        if (r->name[i] != name[i])
            return 0;
    }
    return 1;
}

/* Looks name up in directory dp. Returns its inode, read from the disk,
   and, if poff is not NULL, the offset of its record; or NULL, with −ENOENT or
   −EIO in *err. */
struct inode *dirlookup(struct inode *dp, const char *name, word *poff, word *err) {
    word n = strlen_k(name);
    for (word k = 0; k * PAGE < dp->size; k++) {
        struct buf *b = dirblock(dp, k, err);
        if (b == NULL)
            return NULL;
        for (word at = 0; at < PAGE;) {
            const struct record *r = record_at(b, at);
            if (r == NULL) {
                brelse(b);
                *err = -EIO;
                return NULL;
            }
            if (is_named(r, name, n)) {
                word inum = r->inum;
                brelse(b);
                if (poff != NULL)
                    *poff = k * PAGE + at;
                struct inode *ip = iget(inum);
                if (ilock(ip) < 0) {
                    iput(ip);
                    *err = -EIO;
                    return NULL;
                }
                return ip;
            }
            at = at + r->len;
        }
        brelse(b);
    }
    *err = -ENOENT;
    return NULL;
}

static void fill(struct record *r, word inum, const char *name, word n) {
    r->inum = inum;
    r->n = (tryte)n;
    r->zero = 0;
    for (word i = 0; i < n; i++)
        r->name[i] = name[i];
}

/* Adds a record (name, inum) to directory dp, which has none of that name.
   Returns 0, or −errno. */
word diradd(struct inode *dp, const char *name, word inum) {
    word n = strlen_k(name);
    word err = 0;
    word blocks = dp->size / PAGE;
    for (word k = 0; k < blocks; k++) {
        struct buf *b = dirblock(dp, k, &err);
        if (b == NULL)
            return err;
        for (word at = 0; at < PAGE;) {
            struct record *r = record_at(b, at);
            if (r == NULL) {
                brelse(b);
                return -EIO;
            }
            word used = r->inum == 0 ? 0 : needed(r->n);
            if (r->len - used >= needed(n)) {
                if (used > 0) {
                    struct record *next = (struct record *)(b->data + at + used);
                    next->len = (tryte)(r->len - used);
                    r->len = (tryte)used;
                    r = next;
                }
                fill(r, inum, name, n);
                bwrite(b);
                brelse(b);
                changed_now(dp);
                return iupdate(dp);
            }
            at = at + r->len;
        }
        brelse(b);
    }
    word bn = bmap(dp, blocks, 1);
    struct buf *b = bn > 0 ? bread(bn) : NULL;
    if (b == NULL) {
        /* An error may leave a new block past the end. */
        ifree_from(dp, blocks);
        iupdate(dp);
        return bn == 0 ? -ENOSPC : -EIO;
    }
    struct record *r = (struct record *)b->data;
    r->len = PAGE;
    fill(r, inum, name, n);
    bwrite(b);
    brelse(b);
    dp->size = dp->size + PAGE;
    changed_now(dp);
    return iupdate(dp);
}

/* Makes the record at offset off of directory dp name inode inum. Returns 0,
   or −EIO. */
word dirset(struct inode *dp, word off, word inum) {
    word err = 0;
    struct buf *b = dirblock(dp, off / PAGE, &err);
    if (b == NULL)
        return err;
    ((struct record *)(b->data + off % PAGE))->inum = inum;
    bwrite(b);
    brelse(b);
    changed_now(dp);
    return iupdate(dp);
}

/* Takes the record at offset off out of directory dp: the one before it in
   the block gets its room. Returns 0, or −EIO. */
word dirremove(struct inode *dp, word off) {
    if (off % PAGE == 0)
        return dirset(dp, off, 0);
    word err = 0;
    struct buf *b = dirblock(dp, off / PAGE, &err);
    if (b == NULL)
        return err;
    struct record *r = record_at(b, 0);
    word at = 0;
    while (r != NULL && at + r->len < off % PAGE) {
        at = at + r->len;
        r = record_at(b, at);
    }
    struct record *gone = record_at(b, off % PAGE);
    if (r == NULL || gone == NULL || at + r->len != off % PAGE) {
        brelse(b);
        return -EIO;
    }
    r->len = (tryte)(r->len + gone->len);
    bwrite(b);
    brelse(b);
    changed_now(dp);
    return iupdate(dp);
}

/* The first name whose record begins at offset off or after it: its inode
   number and the name, with a 0 after it. sure says that a record begins at
   off, as it does at 0 and at what this returned before if dp has not changed
   since. Returns the offset after the record, −1 at the end, or −EIO. */
word dirent_at(struct inode *dp, word off, word sure, word *inum, char *name) {
    for (word k = off / PAGE; k * PAGE < dp->size; k++) {
        word err = 0;
        struct buf *b = dirblock(dp, k, &err);
        if (b == NULL)
            return err;
        for (word at = sure && k == off / PAGE ? off % PAGE : 0; at < PAGE;) {
            const struct record *r = record_at(b, at);
            if (r == NULL) {
                brelse(b);
                return -EIO;
            }
            if (r->inum != 0 && k * PAGE + at >= off) {
                *inum = r->inum;
                for (word i = 0; i < r->n; i++)
                    name[i] = r->name[i];
                name[r->n] = 0;
                word next = k * PAGE + at + r->len;
                brelse(b);
                return next;
            }
            at = at + r->len;
        }
        brelse(b);
    }
    return -1;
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
    name[n] = 0;
    while (*path == '/')
        path++;
    return path;
}

/* Copies the target of the symbolic link ip, with a 0 after it, to target,
   which has room for MAXPATH octets. Returns its length, or −EIO. */
word readtarget(struct inode *ip, char *target) {
    word n = ip->size;
    if (n <= 0 || n >= MAXPATH || readi(ip, 0, (word)target, 0, n) != n)
        return -EIO;
    target[n] = 0;
    return n;
}

/* The path that is walked, and the target of a link in it. */
static char walked[MAXPATH];
static char target[MAXPATH];

/* What is left of the path, at rest in walked, goes after the target of the
   link ip. slash says whether a '/' followed the link. Returns 0, or
   −errno. */
static word expand(struct inode *ip, const char *rest, word slash) {
    word n = readtarget(ip, target);
    if (n < 0)
        return n;
    word left = strlen_k(rest);
    if (n + slash + left >= MAXPATH)
        return -ENAMETOOLONG;
    /* The rest moves first: up or down, so that none is lost. */
    word from = (word)(rest - walked);
    word to = n + slash;
    if (to <= from) {
        for (word i = 0; i <= left; i++)
            walked[to + i] = walked[from + i];
    } else {
        for (word i = left; i >= 0; i--)
            walked[to + i] = walked[from + i];
    }
    for (word i = 0; i < n; i++)
        walked[i] = target[i];
    if (slash)
        walked[n] = '/';
    return 0;
}

/* Walks path. With parent, stops one element early and puts the last
   element in name. A symbolic link in the last element is followed if follow
   is 1 or a '/' comes after it. Returns NULL, with −errno in *err, if it
   cannot. A path without a '/' first starts at from, or, if that is NULL, at
   the working directory. */
static struct inode *namex(struct inode *from, const char *path, word parent, word follow, char *name, word *err) {
    struct inode *ip = *path == '/' ? iget(ROOTINO) : idup(from != NULL ? from : myproc()->cwd);
    *err = ilock(ip);
    word n = strlen_k(path);
    if (n >= MAXPATH)
        *err = -ENAMETOOLONG;
    else
        memmove_t((tryte *)walked, (const tryte *)path, n + 1);
    path = walked;
    word len = 0;
    word links = 0;
    word slash = 0;               /* whether a '/' follows the last element */
    while (*err == 0) {
        const char *rest = skipelem(path, name, &len);
        if (rest == NULL)
            break;
        slash = (word)(rest[-1] == '/');
        path = rest;
        word last = (word)(*path == 0);
        if (ip->type != T_DIR)
            *err = -ENOTDIR;
        else if (len > DIRSIZ)
            *err = -ENAMETOOLONG;
        else if (parent && last && ip->nlink == 0)
            *err = -ENOENT;       /* nothing can be added to what was removed */
        else
            *err = allowed(ip, MAY_EXEC);
        if (*err != 0)
            break;
        struct inode *next = dirlookup(ip, name, NULL, err);
        if (next != NULL && next->type == T_LINK && (!last || follow || slash)) {
            links++;
            *err = links > MAXLINKS ? -ELOOP : expand(next, path, slash);
            iput(next);
            path = walked;
            if (*err == 0 && *path == '/') {
                iput(ip);
                ip = iget(ROOTINO);
                *err = ilock(ip);
            }
            slash = 0;
            continue;
        }
        if (parent && last) {
            if (next != NULL)
                iput(next);
            if (*err != 0 && *err != -ENOENT)
                break;
            *err = 0;
            return ip;
        }
        if (next != NULL) {
            iput(ip);
            ip = next;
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

struct inode *namei(struct inode *from, const char *path, word follow, word *err) {
    char name[DIRSIZ + 1];
    return namex(from, path, 0, follow, name, err);
}

struct inode *nameiparent(struct inode *from, const char *path, word follow, char *name, word *err) {
    return namex(from, path, 1, follow, name, err);
}

/* The blocks and the inodes of the disk, and how many of each are free. Returns 0, or
   −EIO. */
word fs_room(word *of) {
    of[0] = sb_size;
    of[1] = 0;
    of[2] = sb_ninodes;
    of[3] = 0;
    for (word base = 0; base < sb_size; base = base + PAGE) {
        struct buf *b = bread(sb_bmapstart + base / PAGE);
        if (b == NULL)
            return -EIO;
        const tryte *map = (const tryte *)b->data;
        for (word i = 0; i < PAGE && base + i < sb_size; i++)
            of[1] = of[1] + (word)(map[i] == 0);
        brelse(b);
    }
    for (word i = 1; i < sb_ninodes; i++) {
        struct buf *b;
        const word *d = dinode(i, &b);
        if (d == NULL)
            return -EIO;
        of[3] = of[3] + (word)(d[0] == 0);
        brelse(b);
    }
    return 0;
}
