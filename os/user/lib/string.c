/* string.c: strings and memory. Memory routines copy whole trytes, which
   hold any value, as spec §11.1 requires. */
#include <errno.h>
#include <stdlib.h>
#include <string.h>

typedef __tryte tryte;

size_t strlen(const char *s) {
    size_t n = 0;
    while (s[n])
        n++;
    return n;
}

int strcmp(const char *a, const char *b) {
    while (*a && *a == *b) {
        a++;
        b++;
    }
    return (int)(unsigned char)*a - (int)(unsigned char)*b;
}

int strncmp(const char *a, const char *b, size_t n) {
    for (size_t i = 0; i < n; i++) {
        if (a[i] != b[i] || a[i] == 0)
            return (int)(unsigned char)a[i] - (int)(unsigned char)b[i];
    }
    return 0;
}

char *strcpy(char *dst, const char *src) {
    char *d = dst;
    while ((*d = *src) != 0) {
        d++;
        src++;
    }
    return dst;
}

char *strncpy(char *dst, const char *src, size_t n) {
    size_t i = 0;
    for (; i < n && src[i]; i++)
        dst[i] = src[i];
    for (; i < n; i++)
        dst[i] = 0;
    return dst;
}

char *strcat(char *dst, const char *src) {
    strcpy(dst + strlen(dst), src);
    return dst;
}

char *strchr(const char *s, int c) {
    for (;; s++) {
        if (*s == (char)c)
            return (char *)s;
        if (*s == 0)
            return NULL;
    }
}

char *strrchr(const char *s, int c) {
    const char *last = NULL;
    for (;; s++) {
        if (*s == (char)c)
            last = s;
        if (*s == 0)
            return (char *)last;
    }
}

/* The first place in s where part is, or NULL. */
char *strstr(const char *s, const char *part) {
    size_t n = strlen(part);
    if (n == 0)
        return (char *)s;
    for (;;) {
        s = strchr(s, part[0]);
        if (s == NULL || strncmp(s, part, n) == 0)
            return (char *)s;
        s++;
    }
}

char *strdup(const char *s) {
    size_t n = strlen(s) + 1;
    char *d = malloc(n);
    if (d != NULL)
        memcpy(d, s, n);
    return d;
}

void *memcpy(void *dst, const void *src, size_t n) {
    tryte *d = dst;
    const tryte *s = src;
    tryte *end = d + n;
    /* By words, if both are aligned to words in the same way. */
    if ((__tword)d % 3 == 0 && (__tword)s % 3 == 0) {
        for (; end - d >= 3; d += 3, s += 3)
            *(__tword *)d = *(const __tword *)s;
    }
    while (d < end)
        *d++ = *s++;
    return dst;
}

void *memmove(void *dst, const void *src, size_t n) {
    tryte *d = dst;
    const tryte *s = src;
    if (d < s) {
        for (size_t i = 0; i < n; i++)
            d[i] = s[i];
    } else {
        for (size_t i = n; i > 0; i--)
            d[i - 1] = s[i - 1];
    }
    return dst;
}

void *memset(void *dst, int c, size_t n) {
    tryte *d = dst;
    tryte t = (tryte)(c & 255);
    tryte *end = d + n;
    if ((__tword)d % 3 == 0) {
        /* Three trytes at a time: t in each of them. */
        __tword w = (__tword)t * (1 + 19683 + 387420489);
        for (; end - d >= 24; d += 24) {
            __tword *e = (__tword *)d;
            e[0] = w;
            e[1] = w;
            e[2] = w;
            e[3] = w;
            e[4] = w;
            e[5] = w;
            e[6] = w;
            e[7] = w;
        }
        for (; end - d >= 3; d += 3)
            *(__tword *)d = w;
    }
    while (d < end)
        *d++ = t;
    return dst;
}

int memcmp(const void *a, const void *b, size_t n) {
    const tryte *x = a;
    const tryte *y = b;
    for (size_t i = 0; i < n; i++) {
        if (x[i] != y[i])
            return x[i] < y[i] ? -1 : 1;
    }
    return 0;
}

char *strerror(int err) {
    switch (err) {
    case 0: return "Success";
    case EPERM: return "Operation not permitted";
    case ENOENT: return "No such file or directory";
    case ESRCH: return "No such process";
    case EINTR: return "Interrupted system call";
    case EIO: return "Input/output error";
    case E2BIG: return "Argument list too long";
    case ENOEXEC: return "Exec format error";
    case EBADF: return "Bad file descriptor";
    case ECHILD: return "No child processes";
    case EBUSY: return "Device or resource busy";
    case EDEADLK: return "Resource deadlock avoided";
    case EAGAIN: return "Resource temporarily unavailable";
    case ENOMEM: return "Cannot allocate memory";
    case EACCES: return "Permission denied";
    case EFAULT: return "Bad address";
    case EEXIST: return "File exists";
    case ENOTDIR: return "Not a directory";
    case EISDIR: return "Is a directory";
    case EINVAL: return "Invalid argument";
    case ENFILE: return "Too many open files in system";
    case EMFILE: return "Too many open files";
    case ENOTTY: return "Inappropriate ioctl for device";
    case EFBIG: return "File too large";
    case ENXIO: return "No such device or address";
    case ENODEV: return "No such device";
    case ENOTSUP: return "Operation not supported";
    case ETXTBSY: return "Text file busy";
    case ENOSPC: return "No space left on device";
    case ESPIPE: return "Illegal seek";
    case EPIPE: return "Broken pipe";
    case EDOM: return "Numerical argument out of domain";
    case EOVERFLOW: return "Value too large for defined data type";
    case EILSEQ: return "Invalid or incomplete multibyte or wide character";
    case ERANGE: return "Numerical result out of range";
    case ENAMETOOLONG: return "File name too long";
    case ELOOP: return "Too many levels of symbolic links";
    case ENOSYS: return "Function not implemented";
    case ENOTEMPTY: return "Directory not empty";
    case ENOTSOCK: return "Socket operation on non-socket";
    case EDESTADDRREQ: return "Destination address required";
    case EMSGSIZE: return "Message too long";
    case EPROTOTYPE: return "Protocol wrong type for socket";
    case ENOPROTOOPT: return "Protocol not available";
    case EPROTONOSUPPORT: return "Protocol not supported";
    case ESOCKTNOSUPPORT: return "Socket type not supported";
    case EAFNOSUPPORT: return "Address family not supported by protocol";
    case EADDRINUSE: return "Address already in use";
    case EADDRNOTAVAIL: return "Cannot assign requested address";
    case ENETDOWN: return "Network is down";
    case ENETUNREACH: return "Network is unreachable";
    case ECONNABORTED: return "Software caused connection abort";
    case ECONNRESET: return "Connection reset by peer";
    case ENOBUFS: return "No buffer space available";
    case EISCONN: return "Transport endpoint is already connected";
    case ENOTCONN: return "Transport endpoint is not connected";
    case ETOOMANYREFS: return "Too many references: cannot splice";
    case ETIMEDOUT: return "Connection timed out";
    case ECONNREFUSED: return "Connection refused";
    case EHOSTUNREACH: return "No route to host";
    case EALREADY: return "Operation already in progress";
    case EINPROGRESS: return "Operation now in progress";
    case EXDEV: return "Invalid cross-device link";
    case EROFS: return "Read-only file system";
    case EMLINK: return "Too many links";
    case ENOLCK: return "No locks available";
    case ENOMSG: return "No message of desired type";
    case EIDRM: return "Identifier removed";
    case ENOLINK: return "Link has been severed";
    case EPROTO: return "Protocol error";
    case EMULTIHOP: return "Multihop attempted";
    case EBADMSG: return "Bad message";
    case EPFNOSUPPORT: return "Protocol family not supported";
    case ENETRESET: return "Network dropped connection on reset";
    case ESTALE: return "Stale file handle";
    case EDQUOT: return "Disk quota exceeded";
    case ECANCELED: return "Operation canceled";
    case EOWNERDEAD: return "Owner died";
    case ENOTRECOVERABLE: return "State not recoverable";
    default: return "Unknown error";
    }
}
