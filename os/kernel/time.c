/* time.c: the clocks of Triune OS (ADR-0044). The real-time clock gives
   the seconds since 1970 at reset and the nominal frequency of TIME
   (spec §9.8); the time is EPOCH + TIME / FREQUENCY. */
#include "kernel.h"

#define EPOCH ((volatile word *)(word)-13122)
#define FREQUENCY ((volatile word *)(word)-13119)
#define BILLION 1000000000
#define CLOCK_REALTIME 0
#define CLOCK_MONOTONIC 1
#define CLOCK_PROCESS_CPUTIME_ID 2
#define CLOCK_THREAD_CPUTIME_ID 3
#define UTIME_NOW 1073741823
#define UTIME_OMIT 1073741822

static word epoch;                /* the seconds since 1970 when TIME was −shift: */
static word shift;                /* the ticks of the second that it was in */
static word frequency;
static word per_tick;             /* nanoseconds in a tick */
static word clock_chan;           /* what sleepers on time wait for */

void clockinit(void) {
    epoch = *EPOCH;
    frequency = *FREQUENCY;
    if (frequency <= 0 || frequency > 1000000 || BILLION % frequency != 0)
        panic("the clock's frequency must divide 10^9 and be at most 10^6");
    per_tick = BILLION / frequency;
}

word clock_frequency(void) {
    return frequency;
}

word now_seconds(void) {
    return epoch + (sbi_time() + shift) / frequency;
}

/* Wakes the processes that slept long enough: the timer calls it. */
void clocktick(void) {
    word now = sbi_time();
    for (word i = 0; i < thread_top; i++) {
        struct thread *t = thread_at(i);
        if (t->state == SLEEPING && t->rests != 0 && t->rests <= now)
            make_ready(t);
    }
}

/* Writes v at dst as n octets, least significant first, in two's
   complement. */
static void octets_of(tryte *dst, word v, word n) {
    for (word i = 0; i < n; i++) {
        word o = v % 256;
        if (o < 0)
            o = o + 256;
        dst[i] = (tryte)o;
        v = (v - o) / 256;
    }
}

/* The value of n octets at src, least significant first, signed; the
   high octets of a long beyond what a word holds must be its sign. */
static word value_of(const tryte *src, word n) {
    word v = 0;
    for (word i = n - 1; i >= 0; i--) {
        word o = (word)src[i];
        if (i == n - 1 && o > 127)
            o = o - 256;
        v = v * 256 + o;
    }
    return v;
}

/* Reads the struct timespec at user address addr: 16 octets, tv_sec and
   tv_nsec. Returns 0, or −errno. */
static word fetch_timespec(word addr, word *sec, word *nsec) {
    tryte ts[16];
    if (copyin(myproc()->space, ts, addr, 16) < 0)
        return -EFAULT;
    if (value_of(ts + 5, 3) != 0 && value_of(ts + 5, 3) != -1)
        return -EINVAL;
    *sec = value_of(ts, 8);
    *nsec = value_of(ts + 8, 8);
    return 0;
}

/* clock_gettime(clockid, ts): CLOCK_REALTIME, from the real-time clock,
   CLOCK_MONOTONIC, since the machine started, or CLOCK_PROCESS_CPUTIME_ID or
   CLOCK_THREAD_CPUTIME_ID, the time that the process or the thread ran. */
word sys_clock_gettime(void) {
    word id = arg(0);
    if (id < CLOCK_REALTIME || id > CLOCK_THREAD_CPUTIME_ID)
        return -EINVAL;
    word t = id == CLOCK_PROCESS_CPUTIME_ID  ? proc_ticks(myproc())
             : id == CLOCK_THREAD_CPUTIME_ID ? thread_ticks(mythread())
             : id == CLOCK_REALTIME          ? sbi_time() + shift
                                             : sbi_time();
    word sec = t / frequency;
    if (id == CLOCK_REALTIME)
        sec = sec + epoch;
    tryte ts[16];
    octets_of(ts, sec, 8);
    octets_of(ts + 8, t % frequency * per_tick, 8);
    if (copyout(myproc()->space, arg(1), ts, 16) < 0)
        return -EFAULT;
    return 0;
}

/* clock_getres(clockid, ts): a tick of the timer, for each clock. */
word sys_clock_getres(void) {
    if (arg(0) < CLOCK_REALTIME || arg(0) > CLOCK_THREAD_CPUTIME_ID)
        return -EINVAL;
    tryte ts[16];
    octets_of(ts, 0, 8);
    octets_of(ts + 8, per_tick, 8);
    return arg(1) != 0 && copyout(myproc()->space, arg(1), ts, 16) < 0 ? -EFAULT : 0;
}

/* clock_settime(clockid, ts): CLOCK_REALTIME, by root, until the machine stops: the
   real-time clock itself cannot be set. */
word sys_clock_settime(void) {
    word sec, nsec;
    word r = fetch_timespec(arg(1), &sec, &nsec);
    if (r < 0)
        return r;
    if (arg(0) != CLOCK_REALTIME || sec < 0 || nsec < 0 || nsec >= BILLION)
        return -EINVAL;
    if (myproc()->euid != 0)
        return -EPERM;
    word now = sbi_time();
    shift = nsec / per_tick - now % frequency;
    epoch = sec - now / frequency;
    if (shift < 0) {
        shift = shift + frequency;
        epoch = epoch - 1;
    }
    clocktick();
    return 0;
}

/* The ticks of the timer in the struct timespec at user address addr,
   rounded up; if since is 1, from the start of the machine to that time since
   1970. Returns 0, or −errno. */
word timespec_ticks(word addr, word *ticks, word since) {
    word sec, nsec;
    word r = fetch_timespec(addr, &sec, &nsec);
    if (r < 0)
        return r;
    if (sec < 0 || nsec < 0 || nsec >= BILLION)
        return -EINVAL;
    if (since)
        sec = sec > epoch ? sec - epoch : 0;
    if (sec > 3000000)
        sec = 3000000;            /* 34 days: the ticks still fit a word */
    *ticks = sec * frequency + (nsec + per_tick - 1) / per_tick - (since ? shift : 0);
    return 0;
}

/* nanosleep(req, rem): sleeps for at least req, in steps of the timer's
   interrupts. A signal with a handler ends it early with EINTR;
   rem is not written. */
word sys_nanosleep(void) {
    word sec, nsec;
    word r = fetch_timespec(arg(0), &sec, &nsec);
    if (r < 0)
        return r;
    if (sec < 0 || nsec < 0 || nsec >= BILLION)
        return -EINVAL;
    if (sec > 3000000)
        sec = 3000000;            /* 34 days: the ticks still fit a word */
    word deadline = start_again(sbi_time() + sec * frequency + (nsec + per_tick - 1) / per_tick);
    while (sbi_time() < deadline) {
        if (interrupted())
            return -ERESTARTNOHAND;
        sleep_until(&clock_chan, deadline);
    }
    return 0;
}

/* The time that struct timespec at addr asks utimensat for, in seconds: now
   if its tv_nsec is UTIME_NOW. Returns 0; 1 for UTIME_OMIT, which leaves the
   time; 2 for UTIME_NOW; or −errno. */
static word fetch_time(word addr, word *sec) {
    word nsec;
    word r = fetch_timespec(addr, sec, &nsec);
    if (r < 0)
        return r;
    if (nsec == UTIME_OMIT)
        return 1;
    if (nsec == UTIME_NOW) {
        *sec = now_seconds();
        return 2;
    }
    return nsec < 0 || nsec >= BILLION ? -EINVAL : 0;
}

/* utimensat(dirfd, path, times, flags): sets a file's times of last access,
   times[0], and of last change, times[1]; to now if times is NULL. Without a
   path the file is that of the descriptor. */
word sys_utimensat(void) {
    static char path[MAXPATH];
    struct inode *base = NULL;
    struct file *f = arg(1) == 0 ? argfd(0, NULL) : NULL;
    word err = 0;
    if (arg(1) != 0)
        err = path_at(0, 1, path, &base);
    else if (f == NULL)
        err = -EBADF;
    else if (f->ip == NULL)
        err = -EINVAL;            /* a pipe has no times */
    if (err < 0)
        return err;
    if (arg(3) != 0 && arg(3) != AT_SYMLINK_NOFOLLOW)
        return -EINVAL;
    word asec = now_seconds();
    word msec = asec;
    word omit_a = 0;
    word omit_m = 0;
    word now = 1;                 /* whether both times are UTIME_NOW */
    if (arg(2) != 0) {
        omit_a = fetch_time(arg(2), &asec);
        omit_m = fetch_time(arg(2) + 16, &msec);
        if (omit_a < 0 || omit_m < 0)
            return omit_a < 0 ? omit_a : omit_m;
        now = (word)(omit_a == 2 && omit_m == 2);
        omit_a = (word)(omit_a == 1);
        omit_m = (word)(omit_m == 1);
    }
    struct inode *ip = f != NULL ? idup(f->ip) : namei(base, path, (word)(arg(3) == 0), &err);
    if (ip == NULL)
        return err;
    if (omit_a && omit_m) {
        iput(ip);
        return 0;
    }
    /* Now is for who may write, any other time for the owner. */
    if (!owns(ip)) {
        err = now ? allowed(ip, MAY_WRITE) : -EPERM;
        if (err < 0) {
            iput(ip);
            return err;
        }
    }
    if (!omit_a)
        ip->atime = asec;
    if (!omit_m)
        ip->mtime = msec;
    ip->ctime = now_seconds();
    err = iupdate(ip);
    iput(ip);
    return err;
}
