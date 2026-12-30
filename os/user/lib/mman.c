/* mman.c: the calls of <sys/mman.h>. */
#include <errno.h>
#include <sys/mman.h>

typedef __tword word;
word __syscall(word n, word a, word b, word c, word d, word e);
word __mmap(word addr, word n, word prot, word flags, word fd, word off);

static int ret(word r) {
    if (r < 0) {
        errno = (int)-r;
        return -1;
    }
    return (int)r;
}

void *mmap(void *addr, size_t n, int prot, int flags, int fd, off_t off) {
    word r = __mmap((word)addr, (word)n, prot, flags, fd, (word)off);
    if (r < 0) {
        errno = (int)-r;
        return MAP_FAILED;
    }
    return (void *)r;
}

int munmap(void *addr, size_t n) {
    return ret(__syscall(215, (word)addr, (word)n, 0, 0, 0));
}

int mprotect(void *addr, size_t n, int prot) {
    return ret(__syscall(226, (word)addr, (word)n, prot, 0, 0));
}

int msync(void *addr, size_t n, int flags) {
    return ret(__syscall(227, (word)addr, (word)n, flags, 0, 0));
}

int posix_madvise(void *addr, size_t n, int advice) {
    (void)n;
    return (size_t)addr % 2187 != 0 || advice < POSIX_MADV_NORMAL || advice > POSIX_MADV_DONTNEED
               ? EINVAL
               : 0;
}
