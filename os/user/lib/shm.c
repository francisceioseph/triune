/* shm.c: memory and semaphores that processes share by a name (POSIX.1-2024). Each is a
   file of /tmp, mapped with MAP_SHARED: they last until the machine's next start, or
   until someone removes them. */
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <semaphore.h>
#include <stdarg.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>
#include "thread.h"

/* Where the object name is: a name is a slash and more that has none. */
static int place(const char *name, const char *kind, char *path) {
    name += *name == '/';
    size_t n = strlen(name);
    if (n == 0 || strchr(name, '/') != NULL) {
        errno = EINVAL;
        return -1;
    }
    if (n > NAME_MAX - 5) {
        errno = ENAMETOOLONG;
        return -1;
    }
    strcpy(path, "/tmp/.");
    strcat(path, kind);
    strcat(path, name);
    return 0;
}

int shm_open(const char *name, int flags, mode_t mode) {
    char path[NAME_MAX + 16];
    return place(name, "shm.", path) < 0 ? -1 : open(path, flags | O_CLOEXEC | O_NOFOLLOW, mode);
}

int shm_unlink(const char *name) {
    char path[NAME_MAX + 16];
    return place(name, "shm.", path) < 0 ? -1 : unlink(path);
}

/* The open ones: opening one again gives the same address. */
struct named {
    struct named *next;
    ino_t file;
    int count;
    sem_t *sem;
};
static struct named *named;
static word named_lock;

/* The semaphore of the file fd, which it closes. */
static sem_t *map(int fd) {
    struct stat st;
    struct named *k = NULL;
    if (fstat(fd, &st) < 0) {
        close(fd);
        return SEM_FAILED;
    }
    HOLD(named_lock);
    for (k = named; k != NULL && k->file != st.st_ino; k = k->next)
        ;
    if (k != NULL)
        k->count++;
    else if ((k = malloc(sizeof *k)) != NULL) {
        void *at = mmap(NULL, sizeof(sem_t), PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
        if (at == MAP_FAILED) {
            free(k);
            k = NULL;
        } else {
            k->file = st.st_ino;
            k->count = 1;
            k->sem = at;
            k->next = named;
            named = k;
        }
    }
    RELEASE(named_lock);
    int e = errno;
    close(fd);
    errno = e;
    return k == NULL ? SEM_FAILED : k->sem;
}

/* A new one gets its value before it gets its name, with link: so nobody finds one that
   is half made. */
sem_t *sem_open(const char *name, int flags, ...) {
    char path[NAME_MAX + 16];
    if (place(name, "sem.", path) < 0)
        return SEM_FAILED;
    va_list ap;
    va_start(ap, flags);
    mode_t mode = flags & O_CREAT ? va_arg(ap, mode_t) : 0;
    unsigned int value = flags & O_CREAT ? va_arg(ap, unsigned int) : 0;
    va_end(ap);
    if (value > SEM_VALUE_MAX) {
        errno = EINVAL;
        return SEM_FAILED;
    }
    int before = errno;
    for (;;) {
        int fd = (flags & O_CREAT) && (flags & O_EXCL) ? -1 : open(path, O_RDWR | O_CLOEXEC | O_NOFOLLOW);
        if (fd >= 0) {
            errno = before;
            return map(fd);
        }
        if (!(flags & O_CREAT) || (!(flags & O_EXCL) && errno != ENOENT))
            return SEM_FAILED;
        char fresh[] = "/tmp/.semXXXXXX";
        fd = mkstemp(fresh);
        if (fd < 0)
            return SEM_FAILED;
        mode_t mask = umask(0);
        umask(mask);
        fchmod(fd, mode & ~mask);
        ftruncate(fd, sizeof(sem_t));
        sem_t *s = mmap(NULL, sizeof(sem_t), PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
        int made = s != MAP_FAILED;
        if (made) {
            sem_init(s, 1, value);
            munmap(s, sizeof(sem_t));
            made = link(fresh, path) == 0;
        }
        int e = errno;
        unlink(fresh);
        if (made) {
            errno = before;
            return map(fd);
        }
        close(fd);
        errno = e;
        if (e != EEXIST || (flags & O_EXCL))
            return SEM_FAILED;
    }
}

int sem_close(sem_t *s) {
    int r = -1;
    HOLD(named_lock);
    for (struct named **at = &named; *at != NULL; at = &(*at)->next) {
        struct named *k = *at;
        if (k->sem != s)
            continue;
        r = 0;
        if (--k->count == 0) {
            *at = k->next;
            munmap(k->sem, sizeof(sem_t));
            free(k);
        }
        break;
    }
    RELEASE(named_lock);
    if (r < 0)
        errno = EINVAL;
    return r;
}

int sem_unlink(const char *name) {
    char path[NAME_MAX + 16];
    return place(name, "sem.", path) < 0 ? -1 : unlink(path);
}
