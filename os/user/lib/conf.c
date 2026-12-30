/* conf.c: sysconf and pathconf, the limits of os/interface.md §6 for programs
   that ask when they run (ADR-0090). */
#include <errno.h>
#include <limits.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/sysinfo.h>
#include <unistd.h>

__tword __syscall(__tword n, __tword a, __tword b, __tword c, __tword d, __tword e);

/* The harts that a process may run on (ADR-0113): the kernel gives a bit for
   each. */
static long harts(void) {
    unsigned long mask = 0;
    long n = 0;
    __syscall(123, 0, sizeof(mask), (__tword)&mask, 0, 0);
    for (; mask != 0; mask >>= 1)
        n += (long)(mask & 1);
    return n;
}

long sysconf(int name) {
    struct sysinfo s;
    switch (name) {
    case _SC_ARG_MAX: return ARG_MAX;
    case _SC_CHILD_MAX: return 31;
    case _SC_CLK_TCK: return 100;
    case _SC_NGROUPS_MAX: return NGROUPS_MAX;
    case _SC_OPEN_MAX: return OPEN_MAX;
    case _SC_STREAM_MAX: return 32;
    case _SC_TZNAME_MAX: return 6;
    case _SC_JOB_CONTROL:
    case _SC_SAVED_IDS:
    case _SC_SHELL: return 1;
    case _SC_VERSION:
    case _SC_FSYNC:
    case _SC_MAPPED_FILES:
    case _SC_MEMORY_PROTECTION:
    case _SC_MONOTONIC_CLOCK:
    case _SC_REGEXP:
    case _SC_SPAWN: return _POSIX_VERSION;
    case _SC_PAGESIZE: return getpagesize();
    case _SC_LINE_MAX: return LINE_MAX;
    case _SC_HOST_NAME_MAX: return 64;
    case _SC_LOGIN_NAME_MAX: return 32;
    case _SC_TTY_NAME_MAX: return 32;
    case _SC_SYMLOOP_MAX: return SYMLOOP_MAX;
    case _SC_GETPW_R_SIZE_MAX:
    case _SC_GETGR_R_SIZE_MAX: return 1024;
    case _SC_NPROCESSORS_CONF:
    case _SC_NPROCESSORS_ONLN: return harts();
    case _SC_PHYS_PAGES:
    case _SC_AVPHYS_PAGES:
        sysinfo(&s);
        return (long)(name == _SC_PHYS_PAGES ? s.totalram : s.freeram + s.bufferram);
    case _SC_THREADS:
    case _SC_REALTIME_SIGNALS:
    case _SC_SEMAPHORES:
    case _SC_2_VERSION: return -1;
    default:
        errno = EINVAL;
        return -1;
    }
}

/* Every file system is the same, so the file only has to be there. */
static long limit(int name) {
    switch (name) {
    case _PC_LINK_MAX: return INT_MAX;
    case _PC_MAX_CANON: return MAX_CANON;
    case _PC_MAX_INPUT: return MAX_INPUT;
    case _PC_NAME_MAX: return NAME_MAX;
    case _PC_PATH_MAX: return PATH_MAX;
    case _PC_PIPE_BUF: return PIPE_BUF;
    case _PC_CHOWN_RESTRICTED:
    case _PC_NO_TRUNC:
    case _PC_2_SYMLINKS: return 1;
    case _PC_VDISABLE: return _POSIX_VDISABLE;
    case _PC_FILESIZEBITS: return 32;
    case _PC_SYMLINK_MAX: return PATH_MAX - 1;
    case _PC_SYNC_IO: return -1;
    default:
        errno = EINVAL;
        return -1;
    }
}

long pathconf(const char *path, int name) {
    struct stat st;
    return stat(path, &st) < 0 ? -1 : limit(name);
}

long fpathconf(int fd, int name) {
    struct stat st;
    return fstat(fd, &st) < 0 ? -1 : limit(name);
}

/* Where the utilities are. */
size_t confstr(int name, char *buf, size_t n) {
    if (name != _CS_PATH) {
        errno = EINVAL;
        return 0;
    }
    return strlcpy(buf, "/bin", n) + 1;
}

/* The one machine that all of them are. */
long gethostid(void) {
    return 0x3b9aca;
}

int getrlimit(int what, struct rlimit *r) {
    rlim_t n = RLIM_INFINITY;
    switch (what) {
    case RLIMIT_CPU:
    case RLIMIT_DATA:
    case RLIMIT_STACK:
    case RLIMIT_AS: break;
    case RLIMIT_FSIZE: n = 1163882034; break;
    case RLIMIT_CORE: n = 0; break;
    case RLIMIT_NPROC: n = 32; break;
    case RLIMIT_NOFILE: n = OPEN_MAX; break;
    default: errno = EINVAL; return -1;
    }
    r->rlim_cur = n;
    r->rlim_max = n;
    return 0;
}

int setrlimit(int what, const struct rlimit *r) {
    struct rlimit now;
    if (getrlimit(what, &now) < 0)
        return -1;
    if (r->rlim_cur != now.rlim_cur || r->rlim_max != now.rlim_max) {
        errno = r->rlim_cur > r->rlim_max ? EINVAL : EPERM;
        return -1;
    }
    return 0;
}
