/* fuzz.c: calls the kernel with numbers and arguments that mean little, to
   see that it answers and goes on. What it does follows from SEED alone, so
   a run that fails can be run again.

   The parent starts children, one after the other, until they made CALLS
   calls; it ends those that do not come back. It ignores every signal but
   SIGKILL, which the children send to themselves only. */
#include <dirent.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/sysinfo.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#ifndef CALLS
#define CALLS 20000               /* in all */
#endif
#ifndef SEED
#define SEED 1
#endif
#define EACH 200                  /* calls of a child, if it lives */
#define ROOM 2300                 /* a little over a page */

typedef __tword word;
word __syscall(word n, word a, word b, word c, word d, word e);
word __mmap(word a, word b, word c, word d, word e, word f);
void __restore_rt(void);

static word state;

/* A number in 0 … n − 1, from a generator of Lehmer: 48271 × state modulo
   2^31 − 1, by Schrage's method, since the product does not fit a word. */
static word pick(word n) {
    state = 48271 * (state % 44488) - 3399 * (state / 44488);
    if (state <= 0)
        state = state + 2147483647;
    return state / 7 % n;
}

static const char *const paths[] = {
    "/w/a", "/w/b", "/w/c", "/w/d", "/w/d/a", "/w/d/b", "/w/d/e", "/w/d/e/f",
    "/w/a/x", "/w/none/x", "a", "b", "d", "d/a", "../w/b", "..", ".", "", "/", "//w//d//",
    "/w/d/", "/w/a/", "/w/d/..", "/w/abcdefghijklmnopqrstuvwx", "/w/abcdefghijklmnopqrstuvwxy",
    "/w/0123456/0123456/0123456/0123456/0123456/0123456/0123456/0123456/0123456/0123456"
    "/0123456/0123456/0123456/0123456/0123456/0123456",
    "/bin/true", "/dev/null", "/dev/console", "/dev/screen", "/dev/pointer",
    "/dev/tty", "/dev/ptmx", "/dev/ptmx", "/dev/pts/0", "/dev/pts/0", "/dev/pts/1",
    "/dev/trace", "/dev/trace", "/dev/network",
};
#define NPATHS ((word)(sizeof paths / sizeof paths[0]))
#define KEPT 14                   /* the last ones, not to be removed */

static int followed;

/* The numbers of os/interface.md §2, without exit and exit_group. */
static const int calls[] = {
    17, 23, 24, 25, 29, 34, 35, 36, 37, 38, 46, 48, 49, 50, 52, 53, 54, 55, 56, 57, 59, 61, 62, 63,
    64, 73, 78, 79, 80, 82, 88, 101, 103, 113, 124, 129, 132, 133, 134, 135, 136, 139, 143, 144,
    145, 146, 154, 155, 156, 157, 160, 165, 166, 172, 173, 174, 175, 176, 177, 179, 214, 215,
    220, 221, 222, 226, 227, 260, 439,
    58, 81, 83, 96, 98, 98, 158, 159, 208, 208,
    33, 33, 43, 44, 67, 68, 95, 112, 114, 147, 148, 149, 150, 25, 25,
    198, 198, 199, 199, 200, 200, 201, 203, 204, 205, 209, 210, 211, 211, 212, 212, 242,
};
#define NCALLS ((word)(sizeof calls / sizeof calls[0]))

static __tword space[ROOM / 3 + 1];    /* what the calls read and write */
static char *vector[4];
static const sigset_t no_signals = 0;

static word small(void) {
    return pick(24) - 2;
}

static word odd_number(void) {
    switch ((int)pick(12)) {
    case 0: return 0;
    case 1: return -1;
    case 2: return -100;
    case 3: return pick(100000);
    case 4: return -pick(100000);
    case 5: return 1620567 - pick(4);         /* the largest file */
    case 6: return 1620567 + pick(4);
    case 7: return 3812798742493;             /* the largest word */
    case 8: return -3812798742493;
    case 9: return 2147483647;
    case 10: return pick(2147483646) * pick(1700);
    default: return pick(2187 * 3);
    }
}

static word address(void) {
    word base = (word)space;
    switch ((int)pick(16)) {
    case 0: return 0;
    case 1: return pick(100000);              /* the kernel */
    case 2: return -pick(20000);              /* its devices */
    case 3: return (word)pick - pick(3); /* the text */
    case 4: return 1549681956 - pick(20);     /* the top of the stack */
    case 5: return (word)sbrk(0) - pick(20);  /* the end of the heap */
    case 6: return odd_number();
    default: return base + pick(ROOM);
    }
}

static word descriptor(void) {
    return pick(10) == 0 ? odd_number() : pick(2) == 0 ? pick(16) : pick(7);
}

/* Where a path starts. */
static word directory(void) {
    return pick(3) == 0 ? descriptor() : -100;
}

static word path(void) {
    return pick(12) == 0 ? address() : (word)paths[pick(NPATHS)];
}

static word path_to_lose(void) {
    return pick(12) == 0 ? address() : (word)paths[pick(NPATHS - KEPT)];
}

static word count(void) {
    return pick(4) == 0 ? odd_number() : pick(ROOM);
}

/* Something for the calls to read: octets, or words of any value. */
static void fill(void) {
    char *octets = (char *)space;
    word at = pick(ROOM - 40);
    word kind = pick(3);
    for (word i = 0; i < 40; i++) {
        if (kind == 0)
            octets[at + i] = (char)(int)pick(256);
        else if (kind == 1)
            octets[at + i] = (char)(int)(pick(8) == 0 ? pick(256) : 0);
        else
            ((__tryte *)space)[at + i] = (__tryte)(pick(19683) - 9841);
    }
}

static void on_signal(int s) {
    (void)s;
}

/* Has signal s do nothing; but a fault ends the process, since it would come
   again for ever. */
static void handle(int s) {
    int fault = s == SIGILL || s == SIGTRAP || s == SIGBUS || s == SIGFPE || s == SIGSEGV;
    signal(s, fault ? SIG_DFL : on_signal);
}

/* How many calls were made, in a file: a child may end at any of them. The
   file keeps its size, so that a full disk does not matter. */
static long tally(long more) {
    char text[10] = "";
    close(31);                    /* so that there is one to open */
    int fd = open("/tally", O_RDWR | O_CREAT, 0666);
    read(fd, text, 9);
    long n = atol(text) + more;
    if (more > 0) {
        sprintf(text, "%09ld", n);
        lseek(fd, 0, SEEK_SET);
        write(fd, text, 9);
    }
    close(fd);
    return n;
}

/* An address where mmap puts things, mostly. */
static word mapped(void) {
    return pick(12) == 0 ? address() : 1262703816 + 2187 * pick(12);
}

static word length(void) {
    return pick(9) == 0 ? odd_number() : 1 + pick(5 * 2187);
}

/* A user or a group. */
static word owner(void) {
    word k = pick(6);
    return k == 0 ? -1 : k == 1 ? odd_number() : k < 4 ? 1000 : 0;
}

/* The flag O_CLOEXEC, or now and then another. */
static word close_on_exec(void) {
    return pick(9) == 0 ? odd_number() : pick(2) * 524288;
}

/* The address of a socket, in *n octets. Three names, or ports of this machine, so that
   they meet. */
static word socket_name(word *n) {
    static unsigned char place[16];
    if (pick(2) == 0) {
        word port = pick(20) == 0 ? pick(65536) : 5000 + pick(3);
        memset(place, 0, sizeof place);
        place[0] = 2;
        place[2] = (unsigned char)(int)(port / 256);
        place[3] = (unsigned char)(int)(port % 256);
        if (pick(4) != 0) {
            place[4] = 127;
            place[7] = 1;
        }
        *n = pick(20) == 0 ? odd_number() : 16;
        return (word)place;
    }
    static char name[40];
    static const char *const at[] = {"/w/s", "/w/t", "/w/d/u"};
    name[0] = (char)(pick(20) == 0 ? (int)pick(256) : 1);
    name[1] = 0;
    strcpy(name + 2, pick(12) == 0 ? paths[pick(20)] : at[pick(3)]);
    *n = pick(12) == 0 ? odd_number() : 2 + (word)strlen(name + 2) + pick(2);
    return pick(20) == 0 ? address() : (word)name;
}

/* What sendmsg and recvmsg take. */
static word message(void) {
    static word m[5];
    static int fds[8];
    for (int i = 0; i < 8; i++)
        fds[i] = (int)descriptor();
    m[0] = address();
    m[1] = count();
    m[2] = pick(12) == 0 ? address() : (word)fds;
    m[3] = pick(2) == 0 ? 0 : pick(12) == 0 ? odd_number() : 1 + pick(8);
    return pick(20) == 0 ? address() : (word)m;
}

/* One call. Those that may wait for ever get an alarm first. */
static void call(word depth) {
    word n = pick(30) == 0 ? pick(500) : calls[pick(NCALLS)];
    word a = small(), b = small(), c = small(), d = small(), e = small();
    if (pick(8) == 0)
        a = address();
    if (pick(8) == 0)
        c = odd_number();
    switch ((int)n) {
    case 93:
    case 94:
        return;
    case 17:
    case 160:
        a = address();
        b = count();
        break;
    case 23:
    case 57:
    case 80:
    case 46:
        a = descriptor();
        b = n == 80 ? address() : odd_number();
        break;
    case 24:
        a = descriptor();
        b = descriptor();
        c = close_on_exec();
        break;
    case 29:
        a = descriptor();
        b = pick(2) == 0 ? 0x5401 + pick(48) : pick(3) == 0 ? 0x80045430 : 0x7401 + pick(3);
        c = address();
        if (pick(4) == 0) {
            b = 0x7501 + pick(2);
            c = pick(2) == 0 ? 0 : small();
        }
        break;
    case 25:
        a = descriptor();
        b = pick(9) == 0 ? 1030 + pick(2) : pick(6) == 0 ? 36 + pick(3) : pick(8);
        c = b == 4 ? pick(2) * 1024 + pick(2) * 2048 : b >= 5 && b < 40 ? address() : small();
        break;
    case 50:
        a = descriptor();
        break;
    case 33:
        a = directory();
        b = path_to_lose();
        c = pick(4) == 0 ? odd_number() : 4096 * pick(3) * pick(3) + pick(512);
        break;
    case 43:
        a = path();
        b = address();
        break;
    case 44:
        a = descriptor();
        b = address();
        break;
    case 67:
    case 68:
        a = descriptor();
        b = address();
        c = count();
        d = small();
        break;
    case 95:
        a = pick(4);
        c = address();
        d = 1 + 4 * pick(4);
        break;
    case 112:
    case 114:
        b = address();
        break;
    case 148:
    case 150:
        a = address();
        b = address();
        c = address();
        break;
    case 34:
    case 35:
    case 48:
    case 439:
        a = directory();
        b = n == 35 ? path_to_lose() : path();
        c = n == 35 ? pick(2) * 512 : pick(8);
        d = pick(4) * 256;
        break;
    case 36:
        a = pick(2) == 0 ? path() : address();
        b = directory();
        c = path();
        break;
    case 53:
    case 54:
        a = directory();
        b = path_to_lose();
        c = n == 53 ? pick(4096) : owner();
        d = owner();
        e = pick(2) * 256;
        break;
    case 52:
    case 55:
        /* The console and the null device stay as they are. */
        a = descriptor();
        if (a >= 0 && a < 3)
            return;
        b = n == 52 ? pick(4096) : owner();
        c = owner();
        break;
    case 82:
        if (pick(9) != 0)
            return;               /* it writes to the disk */
        a = descriptor();
        break;
    case 143:
    case 144:
    case 145:
    case 146:
        /* A child that is no longer root gets little done. */
        if (pick(9) != 0)
            return;
        a = owner();
        b = owner();
        break;
    case 78:
    case 79:
        a = directory();
        b = path();
        c = address();
        d = n == 78 ? count() : pick(2) * 256;
        break;
    case 37:
    case 38:
        a = directory();
        b = n == 38 ? path_to_lose() : path();
        c = directory();
        d = n == 38 ? path_to_lose() : path();
        break;
    case 49:
        a = path();
        break;
    case 56:
        a = directory();
        b = path();
        c = pick(3) + pick(2) * 64 + pick(2) * 512 + pick(2) * 1024 + (pick(9) == 0 ? 128 : 0)
            + (pick(9) == 0 ? 131072 : 0) + pick(2) * 256 + pick(2) * 2048 + close_on_exec();
        d = pick(4096);
        break;
    case 59:
        a = address();
        b = close_on_exec();
        break;
    case 198:
    case 199:
        a = pick(20) == 0 ? small() : 1 + (n == 198 && pick(3) != 0);
        b = pick(20) == 0 ? odd_number() : 1 + 2048 * pick(2) + 524288 * pick(2);
        c = pick(20) == 0;
        d = address();
        break;
    case 200:
    case 203:
        a = descriptor();
        b = socket_name(&c);
        break;
    case 96:
        a = 0;                    /* at the end of a thread the kernel writes there */
        break;
    case 98:
        a = (word)space + 3 * pick(3);
        if (pick(9) == 0)
            a = address();
        b = pick(9) == 0 ? odd_number() : pick(3) == 0 ? 0 : pick(3) == 0 ? 9 + 256 * pick(2) : 1;
        c = pick(3) != 0 ? 0 : small();
        d = pick(3) == 0 ? address() : 0;
        break;
    case 158:
    case 159:
        a = pick(9) == 0 ? odd_number() : pick(30);
        b = address();
        break;
    case 208:
        a = descriptor();
        b = pick(2) == 0 ? 1 : 6;
        c = pick(3) == 0 ? pick(32) : 1 + pick(2);
        d = address();
        e = pick(9) == 0 ? odd_number() : 4;
        break;
    case 201:
    case 210:
    case 242:
        a = descriptor();
        b = pick(9) == 0 ? odd_number() : n == 242 ? 0 : pick(3);
        break;
    case 204:
    case 205:
        a = descriptor();
        b = address();
        break;
    case 209:
        a = descriptor();
        b = pick(9) != 0;
        c = pick(32);
        d = address();
        break;
    case 211:
    case 212:
        a = descriptor();
        b = message();
        c = pick(20) == 0 ? odd_number() : 64 * pick(2) + (n == 212 ? 2 * pick(2) : 0);
        break;
    case 61:
    case 63:
    case 64:
        a = descriptor();
        b = address();
        c = count();
        break;
    case 62:
        a = descriptor();
        b = pick(2) == 0 ? odd_number() : pick(ROOM);
        c = pick(4);
        break;
    case 73:
        a = address();
        b = pick(5);
        c = address();
        d = pick(4) == 0 ? address() : 0;
        e = pick(9) == 0 ? small() : 8;
        break;
    case 88:
        a = directory();
        b = pick(5) == 0 ? 0 : path();
        c = address();
        break;
    case 101:
    case 113:
        a = n == 101 ? address() : pick(3);
        b = address();
        break;
    case 103:
        a = pick(6) == 0;
        b = address();
        c = address();
        break;
    case 129:
        /* A signal for this process, or its group, or no one. */
        a = pick(3) == 0 ? 0 : pick(8) == 0 ? 30000 : getpid();
        if (a == 0 && getpgid(0) != getpid())
            a = getpid();
        b = pick(34) - 1;
        if (b == 9 && a == 0)
            b = 15;
        break;
    case 134:
        a = pick(33);
        b = address();
        c = address();
        d = 8;
        break;
    case 135:
        a = pick(4);
        b = address();
        c = address();
        d = 8;
        break;
    case 139:
        if (pick(20) != 0)
            return;               /* without a frame, it ends the process */
        break;
    case 133:
        /* Most sets block the alarm. */
        a = pick(40) == 0 ? address() : (word)&no_signals;
        b = 8;
        break;
    case 154:
        a = pick(2) == 0 ? 0 : getpid();
        b = pick(2) == 0 ? 0 : getpid();
        break;
    case 132:
        a = address();
        b = pick(2) == 0 ? 0 : address();
        break;
    case 165:
    case 179:
        a = n == 179 ? address() : pick(4) - 2;
        b = address();
        break;
    case 215:
    case 226:
    case 227:
        a = mapped();
        b = length();
        c = pick(8);
        break;
    case 214:
        a = pick(2) == 0 ? (word)sbrk(0) + pick(30000) - 10000 : odd_number();
        if (a < (word)sbrk(0) - 10000)
            a = 0;                /* its own data must stay */
        break;
    case 220:
        if (depth > 0)
            return;
        a = pick(3) == 0 ? 16657 : 17;
        b = pick(9) == 0;
        break;
    case 221:
        a = path();
        b = pick(2) == 0 ? (word)vector : address();
        c = pick(2) == 0 ? 0 : address();
        break;
    case 260:
        a = pick(2) == 0 ? -1 : small();
        b = pick(2) == 0 ? 0 : address();
        c = pick(12);
        d = pick(9) == 0;
        break;
    case 136:
        a = address();
        b = pick(5) == 0 ? small() : 8;
        break;
    case 156:
        a = pick(2) == 0 ? 0 : small();
        break;
    case 157:
        if (pick(5) != 0)
            return;               /* it leaves the terminal */
        break;
    default:
        break;
    }
    if (n == 63 || n == 64 || n == 73 || n == 101 || n == 133 || n == 260 || n == 203
        || n == 211 || n == 212 || n == 242 || n == 98 || followed) {
        static long soon[4] = {0, 0, 0, 20000};
        signal(SIGALRM, on_signal);
        sigprocmask(SIG_SETMASK, &no_signals, NULL);
        __syscall(103, 0, (word)soon, 0, 0, 0);
    }
    if (n == 222) {
        word flags = 1 + pick(2) + (pick(2) == 0 ? 32 : 0) + (pick(5) == 0 ? 16 : 0);
        word at = __mmap(mapped(), length(), pick(8), flags, descriptor(), 2187 * pick(3));
        /* Use it: a page that is not there, or not for this, ends the child. */
        if (at > 0 && pick(3) == 0)
            *(volatile __tryte *)(at + pick(2187)) = (__tryte)pick(300);
        return;
    }
    word r = __syscall(n, a, b, c, d, e);
    if (n == 220 && r == 0) {
        for (word i = pick(20); i > 0; i--)
            call(depth + 1);
        _exit(0);
    }
    /* Who follows its own calls, and does not read, waits for room after each. */
    if (n == 29 && r == 0 && (b == 0x7501 || b == 0x7502))
        followed = 1;
    /* A handler at any address ends the process at its signal. */
    if (n == 134 && r == 0 && pick(10) != 0)
        handle((int)a);
}

static void child(void) {
    setpgid(0, 0);
    /* The console waits for ever, and what it shows is of no use. */
    for (int fd = 0; fd < 3; fd++)
        close(fd);
    open("/dev/null", O_RDWR);
    dup(0);
    dup(0);
    chdir("/w");
    /* One in three is no root, and the files of the others may be closed. */
    if (pick(3) == 0) {
        setgid(1000);
        setuid(1000);
    }
    for (int s = 1; s < NSIG; s++)
        handle(s);
    vector[0] = "fuzz";
    vector[1] = "again";
    for (int i = 0; i < EACH; i++) {
        if (pick(4) == 0)
            fill();
        call(0);
        if (i % 10 == 9)
            tally(10);
    }
    _exit(0);
}

/* Waits for child pid, and ends it after about five seconds: returns 1 then. */
static int wait_for(pid_t pid) {
    struct timespec tick = {0, 20000000};
    int st;
    int i;
    for (i = 0; waitpid(pid, &st, WNOHANG) == 0; i++) {
        if (i == 250)
            kill(pid, SIGKILL);
        nanosleep(&tick, NULL);
    }
    return i > 250;
}

/* Removes what is in the current directory, so that the disk has room. */
static void clear(void) {
    DIR *d = opendir(".");
    struct dirent *e;
    while (d != NULL && (e = readdir(d)) != NULL) {
        if (strcmp(e->d_name, ".") == 0 || strcmp(e->d_name, "..") == 0)
            continue;
        if (unlink(e->d_name) == 0 || chdir(e->d_name) < 0)
            continue;
        clear();
        chdir("..");
        rmdir(e->d_name);
    }
    if (d != NULL)
        closedir(d);
}

/* The pages that nothing needs. */
static long unused(void) {
    struct sysinfo s;
    sysinfo(&s);
    return (long)(s.freeram + s.bufferram);
}

/* How many pages the heap could grow by, which is what is left to promise. */
static long most(void) {
    long n = 0;
    while (sbrk(2187) != (void *)-1)
        n++;
    sbrk(-n * 2187);
    return n;
}

/* Touches every page of this program, and writes to those of its data, whose
   first tryte keeps its value: none is given or copied later. */
static void touch_all(void) {
    int fds[2];
    pipe(fds);
    char c;
    long at = ((long)sbrk(0) - 1) / 2187 * 2187;
    for (;; at -= 2187) {
        write(fds[1], "x", 1);
        __tryte was = *(volatile __tryte *)at;
        if (read(fds[0], (char *)at, 1) != 1)
            break;                /* a constant */
        *(volatile __tryte *)at = was;
    }
    read(fds[0], &c, 1);
    close(fds[0]);
    close(fds[1]);
    for (; at >= 1162261467; at -= 2187)
        c = (char)*(volatile __tryte *)at;
}

/* Has this process and init use what they will later: the heap of clear's
   opendir, and the pages that init reads when it waits for an orphan. */
static void warm(void) {
    DIR *open_ones[8];
    for (int i = 0; i < 8; i++) {
        open_ones[i] = opendir("/");
        readdir(open_ones[i]);
    }
    for (int i = 0; i < 8; i++)
        closedir(open_ones[i]);
    for (int i = 0; i < 3; i++) {
        if (fork() == 0) {
            fork();
            _exit(0);
        }
        wait(NULL);
    }
    sleep(1);
}

int main(void) {
    setpgid(0, 0);
    for (int s = 1; s < NSIG; s++)
        signal(s, SIG_IGN);
    signal(SIGCHLD, SIG_DFL);     /* ignored, it would leave no child to wait for */
    umask(0);
    mkdir("/w", 0777);
    pid_t last = getpid();
    tally(1);
    int i;
    int stuck = 0;
    warm();
    most();
    touch_all();
    long promised = most(), pages = unused();
    for (i = 0; tally(0) < CALLS && i < CALLS / 10; i++) {
        state = (SEED + i) * 1000003 % 2147483646 + 1;
        pid_t pid = fork();
        if (pid == 0)
            child();
        if (pid < 0)
            continue;
        stuck += wait_for(pid);
        /* Its children too: init waits for them. */
        pid_t next = fork();
        if (next == 0)
            _exit(0);
        for (pid_t p = last + 1; p < next; p++)
            kill(p, SIGKILL);
        waitpid(next, NULL, 0);
        last = next;
        if (i % 20 == 19) {
            mkdir("/w", 0777);
            chmod("/w", 0777);
            if (chdir("/w") == 0)
                clear();
            chdir("/");
        }
    }
    /* An end of a connection remembers it for a minute. */
    sleep(70);
    /* The system still works. */
    int fd = open("/after", O_RDWR | O_CREAT, 0644);
    char buf[6] = "";
    write(fd, "still", 5);
    lseek(fd, 0, SEEK_SET);
    read(fd, buf, 5);
    close(fd);
    pages -= unused();
    promised -= most();
    printf("%ld calls, of %d children, %d stuck, lost %ld pages and %ld promises: %s here\n",
           tally(0) - 1, i, stuck, pages, promised, buf);
    return tally(0) < CALLS;
}
