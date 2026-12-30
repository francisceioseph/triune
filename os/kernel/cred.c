/* cred.c: who a process is, and what that lets it do with a file
   (ADR-0086). User 0 may do everything, but runs only what somebody may. */
#include "kernel.h"

#define ID_MAX 4294967294         /* 2^32 − 2: 2^32 − 1 is (uid_t)−1 */

/* Whether p is in group gid: own, its real or effective one, or one of the others
   (ADR-0125). */
word in_group(struct proc *p, word own, word gid) {
    word in = (word)(own == gid);
    for (word i = 0; i < p->ngroups && !in; i++)
        in = (word)(p->groups[i] == gid);
    return in;
}

/* Whether the current process, as user uid and with gid as its own group, may use
   ip as want says, a sum of MAY_READ, MAY_WRITE and MAY_EXEC: 0, or −EACCES. */
word allowed_to(struct inode *ip, word uid, word gid, word want) {
    int mode = (int)ip->mode;
    if (uid == 0) {
        word runs = (word)(ip->type == T_DIR || (mode & 73) != 0);    /* 0111 */
        return ((int)want & MAY_EXEC) == 0 || runs ? 0 : -EACCES;
    }
    int bits = uid == ip->uid ? mode / 64
               : in_group(myproc(), gid, ip->gid) ? mode / 8 : mode;
    return (bits & (int)want) == (int)want ? 0 : -EACCES;
}

/* The same for the effective user and group of the current process. */
word allowed(struct inode *ip, word want) {
    struct proc *p = myproc();
    return allowed_to(ip, p->euid, p->egid, want);
}

/* Whether the current process may change what only the owner of ip may. */
word owns(struct inode *ip) {
    word euid = myproc()->euid;
    return (word)(euid == 0 || euid == ip->uid);
}

/* Whether the names of directory dp may change: 0, or −EACCES. If ip, which
   may be NULL, is what loses its name, a sticky dp asks for more. */
word may_change(struct inode *dp, struct inode *ip) {
    word err = allowed(dp, MAY_WRITE + MAY_EXEC);
    if (err == 0 && ip != NULL && ((int)dp->mode & S_ISVTX) && !owns(dp) && !owns(ip))
        err = -EPERM;
    return err;
}

/* Gives the new inode ip, made in dp, its owner, group and mode. */
void own_new(struct inode *ip, struct inode *dp, word mode) {
    struct proc *p = myproc();
    int m = (int)mode & 4095 & ~(int)p->umask;                        /* 07777 */
    ip->uid = p->euid;
    ip->gid = p->egid;
    if ((int)dp->mode & S_ISGID) {
        ip->gid = dp->gid;
        if (ip->type == T_DIR)
            m = m | S_ISGID;
        else if (p->euid != 0 && !in_group(p, p->egid, ip->gid))
            m = m & ~S_ISGID;
    }
    ip->mode = ip->type == T_LINK ? 511 : (word)m;                    /* 0777 */
}

/* Takes away the bits that make a program run as its owner or its group. */
static void unset_ids(struct inode *ip) {
    if (ip->type == T_FILE)
        ip->mode = (word)((int)ip->mode & ~(S_ISUID | S_ISGID));
}

/* The current process changes the data of ip, whose inode is written after: what
   anyone but root writes does not run as its owner. */
void written(struct inode *ip) {
    if (myproc()->euid != 0)
        unset_ids(ip);
}

/* fchmodat and fchmod: the mode of ip. */
word change_mode(struct inode *ip, word mode) {
    if (!owns(ip))
        return -EPERM;
    int m = (int)mode & 4095;
    struct proc *p = myproc();
    if (p->euid != 0 && !in_group(p, p->egid, ip->gid) && ip->type != T_DIR)
        m = m & ~S_ISGID;
    ip->mode = (word)m;
    ip->ctime = now_seconds();
    return iupdate(ip);
}

/* An id that a call got: −1 or 2^32 − 1 for "leave it", which gives −1;
   −EINVAL if it is none. */
static word id_of(word a) {
    if (a == -1 || a == ID_MAX + 1)
        return -1;
    return a < 0 || a > ID_MAX ? -EINVAL : a;
}

/* fchownat and fchown: the owner and the group of ip, each unless it is
   (uid_t)−1. */
word change_owner(struct inode *ip, word uid, word gid) {
    struct proc *p = myproc();
    uid = id_of(uid);
    gid = id_of(gid);
    if (uid < -1 || gid < -1)
        return -EINVAL;
    if (p->euid != 0 && (!owns(ip) || (uid != -1 && uid != ip->uid)
                         || (gid != -1 && gid != ip->gid && !in_group(p, p->egid, gid))))
        return -EPERM;
    if (uid == -1 && gid == -1)
        return 0;
    if (uid != -1)
        ip->uid = uid;
    if (gid != -1)
        ip->gid = gid;
    unset_ids(ip);
    ip->ctime = now_seconds();
    return iupdate(ip);
}

/* Whether the current process may send a signal to p. */
word may_signal(struct proc *p) {
    struct proc *me = myproc();
    return (word)(me->euid == 0 || me->euid == p->uid || me->euid == p->suid
                  || me->uid == p->uid || me->uid == p->suid);
}

word sys_getuid(void) {
    return myproc()->uid;
}

word sys_geteuid(void) {
    return myproc()->euid;
}

word sys_getgid(void) {
    return myproc()->gid;
}

word sys_getegid(void) {
    return myproc()->egid;
}

static word put_three(word a, word b, word c) {
    word v[3] = {a, b, c};
    tryte o[4];
    for (word i = 0; i < 3; i++) {
        set_octets(o, v[i], 4);
        if (copyout(myproc()->space, arg(i), o, 4) < 0)
            return -EFAULT;
    }
    return 0;
}

/* setresuid(real, effective, saved) and setresgid: −1 leaves one. Who is not root may
   only choose among those that it has. */
static word set_three(word *real, word *effective, word *saved) {
    word *has[3] = {real, effective, saved};
    word new[3];
    for (word i = 0; i < 3; i++) {
        new[i] = id_of(arg(i));
        if (new[i] < -1)
            return -EINVAL;
        if (new[i] == -1)
            new[i] = *has[i];
        else if (myproc()->euid != 0 && new[i] != *real && new[i] != *effective && new[i] != *saved)
            return -EPERM;
    }
    for (word i = 0; i < 3; i++)
        *has[i] = new[i];
    return 0;
}

word sys_setresuid(void) {
    struct proc *p = myproc();
    return set_three(&p->uid, &p->euid, &p->suid);
}

word sys_setresgid(void) {
    struct proc *p = myproc();
    return set_three(&p->gid, &p->egid, &p->sgid);
}

/* getresuid(real, effective, saved) and getresgid: writes each there. */
word sys_getresuid(void) {
    return put_three(myproc()->uid, myproc()->euid, myproc()->suid);
}

word sys_getresgid(void) {
    return put_three(myproc()->gid, myproc()->egid, myproc()->sgid);
}

/* umask(mask): returns the last one. */
word sys_umask(void) {
    struct proc *p = myproc();
    word old = p->umask;
    p->umask = (word)((int)(arg(0) % 4096) & 511);
    return old;
}

/* setuid(uid): user 0 becomes uid for good; another moves between its real
   and its saved user. */
word sys_setuid(void) {
    struct proc *p = myproc();
    word id = id_of(arg(0));
    if (id < 0)
        return -EINVAL;
    if (p->euid == 0) {
        p->uid = id;
        p->suid = id;
    } else if (id != p->uid && id != p->suid)
        return -EPERM;
    p->euid = id;
    return 0;
}

word sys_setgid(void) {
    struct proc *p = myproc();
    word id = id_of(arg(0));
    if (id < 0)
        return -EINVAL;
    if (p->euid == 0) {
        p->gid = id;
        p->sgid = id;
    } else if (id != p->gid && id != p->sgid)
        return -EPERM;
    p->egid = id;
    return 0;
}

/* setreuid(real, effective), each unless it is −1. The saved user becomes the
   effective one if the real one is set, or the effective to another than the
   real one. */
word sys_setreuid(void) {
    struct proc *p = myproc();
    word r = id_of(arg(0));
    word e = id_of(arg(1));
    if (r < -1 || e < -1)
        return -EINVAL;
    if (p->euid != 0 && ((r != -1 && r != p->uid && r != p->euid)
                         || (e != -1 && e != p->uid && e != p->euid && e != p->suid)))
        return -EPERM;
    word saves = (word)(r != -1 || (e != -1 && e != p->uid));
    if (r != -1)
        p->uid = r;
    if (e != -1)
        p->euid = e;
    if (saves)
        p->suid = p->euid;
    return 0;
}

word sys_setregid(void) {
    struct proc *p = myproc();
    word r = id_of(arg(0));
    word e = id_of(arg(1));
    if (r < -1 || e < -1)
        return -EINVAL;
    if (p->euid != 0 && ((r != -1 && r != p->gid && r != p->egid)
                         || (e != -1 && e != p->gid && e != p->egid && e != p->sgid)))
        return -EPERM;
    word saves = (word)(r != -1 || (e != -1 && e != p->gid));
    if (r != -1)
        p->gid = r;
    if (e != -1)
        p->egid = e;
    if (saves)
        p->sgid = p->egid;
    return 0;
}

/* getgroups(size, address): how many other groups there are, which it writes unless
   size is 0. In memory a group has 4 octets. */
word sys_getgroups(void) {
    struct proc *p = myproc();
    if (arg(0) < 0 || (arg(0) > 0 && arg(0) < p->ngroups))
        return -EINVAL;
    tryte octets[4 * NGROUPS];
    for (word i = 0; i < p->ngroups; i++)
        set_octets(octets + 4 * i, p->groups[i], 4);
    if (arg(0) > 0 && copyout(p->space, arg(1), octets, 4 * p->ngroups) < 0)
        return -EFAULT;
    return p->ngroups;
}

/* setgroups(size, address): only user 0 says in which groups a process is. */
word sys_setgroups(void) {
    struct proc *p = myproc();
    word n = arg(0);
    tryte octets[4 * NGROUPS];
    if (p->euid != 0)
        return -EPERM;
    if (n < 0 || n > NGROUPS)
        return -EINVAL;
    if (copyin(p->space, octets, arg(1), 4 * n) < 0)
        return -EFAULT;
    for (word i = 0; i < n; i++) {
        word id = octets_value(octets + 4 * i, 4);
        p->groups[i] = id < 0 ? id + ID_MAX + 2 : id;
    }
    p->ngroups = n;
    return 0;
}

/* fork: np is who p is. */
void cred_fork(struct proc *p, struct proc *np) {
    np->uid = p->uid;
    np->euid = p->euid;
    np->suid = p->suid;
    np->gid = p->gid;
    np->egid = p->egid;
    np->sgid = p->sgid;
    for (word i = 0; i < p->ngroups; i++)
        np->groups[i] = p->groups[i];
    np->ngroups = p->ngroups;
    np->umask = p->umask;
}
