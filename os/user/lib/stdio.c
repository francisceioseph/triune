/* stdio.c: buffered streams and formatted output.

   Standard output is flushed at each new line, standard error at once.
   printf understands the flags '-' and '0', a width and a precision, each
   a number or '*', the lengths 'l' and 'z', and the conversions
   d i u x X o c s p and %. */
#include <errno.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

struct FILE {
    int fd;
    int unbuffered;
    int line;                     /* flush output at each new line */
    int rpos, rlen;               /* read buffer */
    int wlen;                     /* write buffer */
    int eof, err;
    char rbuf[BUFSIZ];
    char wbuf[BUFSIZ];
};

static FILE std_files[3];
static int std_ready;
FILE *stdin = &std_files[0];
FILE *stdout = &std_files[1];
FILE *stderr = &std_files[2];

static void setup(void) {
    if (std_ready)
        return;
    std_ready = 1;
    for (int i = 0; i < 3; i++) {
        std_files[i].fd = i;
        std_files[i].unbuffered = 0;
        std_files[i].line = 0;
        std_files[i].rpos = 0;
        std_files[i].rlen = 0;
        std_files[i].wlen = 0;
        std_files[i].eof = 0;
        std_files[i].err = 0;
    }
    std_files[1].line = 1;
    std_files[2].unbuffered = 1;
}

/* The flags of open for the mode of fopen, or -1: r, w or a, then b, which
   changes nothing, +, e, for O_CLOEXEC, and x, for O_EXCL. */
static int mode_flags(const char *mode) {
    int flags = 0;
    int access = mode[0] == 'r' ? O_RDONLY : O_WRONLY;
    if (mode[0] == 'w')
        flags = O_CREAT | O_TRUNC;
    else if (mode[0] == 'a')
        flags = O_CREAT | O_APPEND;
    else if (mode[0] != 'r') {
        errno = EINVAL;
        return -1;
    }
    for (int i = 1; mode[i] != 0; i++) {
        if (mode[i] == '+')
            access = O_RDWR;
        else if (mode[i] == 'e')
            flags |= O_CLOEXEC;
        else if (mode[i] == 'x')
            flags |= O_EXCL;
    }
    return flags | access;
}

FILE *fopen(const char *path, const char *mode) {
    int flags = mode_flags(mode);
    int fd = flags < 0 ? -1 : open(path, flags, 0666);
    if (fd < 0)
        return NULL;
    FILE *f = fdopen(fd, mode);
    if (f == NULL)
        close(fd);
    return f;
}

FILE *fdopen(int fd, const char *mode) {
    int flags = mode_flags(mode);
    int now = flags < 0 ? -1 : fcntl(fd, F_GETFL);
    if (now < 0)
        return NULL;
    if ((now & O_ACCMODE) != O_RDWR && (now & O_ACCMODE) != (flags & O_ACCMODE)) {
        errno = EINVAL;
        return NULL;
    }
    if (flags & O_APPEND)
        fcntl(fd, F_SETFL, now | O_APPEND);
    if (flags & O_CLOEXEC)
        fcntl(fd, F_SETFD, FD_CLOEXEC);
    FILE *f = malloc(sizeof(FILE));
    if (f == NULL)
        return NULL;
    f->fd = fd;
    f->unbuffered = 0;
    f->line = 0;
    f->rpos = 0;
    f->rlen = 0;
    f->wlen = 0;
    f->eof = 0;
    f->err = 0;
    return f;
}

int fflush(FILE *f) {
    setup();
    if (f == NULL) {
        fflush(stdout);
        return fflush(stderr);
    }
    int done = 0;
    while (done < f->wlen) {
        ssize_t n = write(f->fd, f->wbuf + done, (size_t)(f->wlen - done));
        if (n <= 0) {
            f->err = 1;
            f->wlen = 0;
            return EOF;
        }
        done += (int)n;
    }
    f->wlen = 0;
    return 0;
}

int fclose(FILE *f) {
    int r = fflush(f);
    if (close(f->fd) < 0)
        r = EOF;
    if (f != stdin && f != stdout && f != stderr)
        free(f);
    return r;
}

int fgetc(FILE *f) {
    setup();
    if (f == stdin)
        fflush(stdout);
    if (f->rpos == f->rlen) {
        if (f->eof)
            return EOF;
        ssize_t n = read(f->fd, f->rbuf, BUFSIZ);
        if (n <= 0) {
            if (n < 0)
                f->err = 1;
            else
                f->eof = 1;
            return EOF;
        }
        f->rpos = 0;
        f->rlen = (int)n;
    }
    unsigned char c = (unsigned char)f->rbuf[f->rpos];
    f->rpos++;
    return c;
}

int getc(FILE *f) {
    return fgetc(f);
}

int getchar(void) {
    return fgetc(stdin);
}

char *fgets(char *s, int n, FILE *f) {
    int i = 0;
    while (i < n - 1) {
        int c = fgetc(f);
        if (c == EOF)
            break;
        s[i] = (char)c;
        i++;
        if (c == '\n')
            break;
    }
    if (i == 0)
        return NULL;
    s[i] = 0;
    return s;
}

/* Reads a line of any length into *line, a block of *cap octets from malloc,
   or NULL, which grows as needed. Returns its length, or −1 at the end. */
ssize_t getline(char **line, size_t *cap, FILE *f) {
    size_t n = 0;
    if (*line == NULL)
        *cap = 0;
    for (;;) {
        if (n + 2 > *cap) {
            size_t more = *cap < 60 ? 120 : 2 * *cap;
            char *p = realloc(*line, more);
            if (p == NULL) {
                errno = ENOMEM;
                return -1;
            }
            *line = p;
            *cap = more;
        }
        int c = fgetc(f);
        if (c != EOF) {
            (*line)[n] = (char)c;
            n++;
        }
        if (c == '\n' || (c == EOF && n > 0)) {
            (*line)[n] = 0;
            return (ssize_t)n;
        }
        if (c == EOF)
            return -1;
    }
}

int fputc(int c, FILE *f) {
    setup();
    f->wbuf[f->wlen] = (char)c;
    f->wlen++;
    if (f->unbuffered || f->wlen == BUFSIZ || (f->line && c == '\n'))
        if (fflush(f) == EOF)
            return EOF;
    return (unsigned char)c;
}

int putc(int c, FILE *f) {
    return fputc(c, f);
}

int putchar(int c) {
    return fputc(c, stdout);
}

int fputs(const char *s, FILE *f) {
    while (*s) {
        if (fputc((unsigned char)*s, f) == EOF)
            return EOF;
        s++;
    }
    return 0;
}

int puts(const char *s) {
    if (fputs(s, stdout) == EOF)
        return EOF;
    return fputc('\n', stdout);
}

size_t fread(void *p, size_t size, size_t n, FILE *f) {
    char *d = p;
    size_t total = size * n;
    size_t i = 0;
    for (; i < total; i++) {
        int c = fgetc(f);
        if (c == EOF)
            break;
        d[i] = (char)c;
    }
    return size == 0 ? 0 : i / size;
}

size_t fwrite(const void *p, size_t size, size_t n, FILE *f) {
    const char *s = p;
    size_t total = size * n;
    for (size_t i = 0; i < total; i++) {
        if (fputc((unsigned char)s[i], f) == EOF)
            return size == 0 ? 0 : i / size;
    }
    return n;
}

int feof(FILE *f) {
    return f->eof;
}

int ferror(FILE *f) {
    return f->err;
}

int fileno(FILE *f) {
    return f->fd;
}

/* A destination of formatted output: a stream, or a string of limited size. */
struct sink {
    FILE *f;
    char *s;
    size_t cap;
    size_t len;
};

static void emit(struct sink *k, char c) {
    if (k->f != NULL) {
        fputc((unsigned char)c, k->f);
    } else if (k->len + 1 < k->cap) {
        k->s[k->len] = c;
    }
    k->len++;
}

static void emit_padded(struct sink *k, const char *s, int len, int width, int left, char pad) {
    if (!left)
        for (int i = len; i < width; i++)
            emit(k, pad);
    for (int i = 0; i < len; i++)
        emit(k, s[i]);
    if (left)
        for (int i = len; i < width; i++)
            emit(k, ' ');
}

static int format(struct sink *k, const char *fmt, va_list ap) {
    char digits[24];
    for (; *fmt; fmt++) {
        if (*fmt != '%') {
            emit(k, *fmt);
            continue;
        }
        fmt++;
        int left = 0;
        char pad = ' ';
        for (;; fmt++) {
            if (*fmt == '-')
                left = 1;
            else if (*fmt == '0')
                pad = '0';
            else
                break;
        }
        int width = 0;
        if (*fmt == '*') {
            fmt++;
            width = va_arg(ap, int);
            if (width < 0) {
                left = 1;
                width = -width;
            }
        }
        while (*fmt >= '0' && *fmt <= '9') {
            width = width * 10 + (*fmt - '0');
            fmt++;
        }
        /* The precision, or −1: the most octets of a string, or the least
           digits of a number, which then gets no zeros for its width. */
        int most = -1;
        if (*fmt == '.') {
            fmt++;
            most = 0;
            if (*fmt == '*') {
                fmt++;
                most = va_arg(ap, int);
            }
            while (*fmt >= '0' && *fmt <= '9') {
                most = most * 10 + (*fmt - '0');
                fmt++;
            }
        }
        int lng = 0;
        while (*fmt == 'l') {
            lng = 1;
            fmt++;
        }
        /* 'z': a size_t or ssize_t, which has the width of an int
           (ADR-0050). */
        if (*fmt == 'z' && !lng)
            fmt++;
        char c = *fmt;
        if (c == 0)
            break;
        if (c == 'd' || c == 'i' || c == 'u' || c == 'x' || c == 'X' || c == 'o' || c == 'p') {
            unsigned long v;
            int neg = 0;
            unsigned long base = c == 'x' || c == 'X' || c == 'p' ? 16 : c == 'o' ? 8 : 10;
            if (c == 'p') {
                v = (unsigned long)va_arg(ap, void *);
            } else if (c == 'd' || c == 'i') {
                long s = lng ? va_arg(ap, long) : (long)va_arg(ap, int);
                if (s < 0) {
                    neg = 1;
                    v = (unsigned long)-s;
                } else {
                    v = (unsigned long)s;
                }
            } else {
                v = lng ? va_arg(ap, unsigned long) : (unsigned long)va_arg(ap, unsigned int);
            }
            int n = 0;
            while (v != 0 || (n == 0 && most != 0)) {
                unsigned long d = v % base;
                digits[n] = (char)(d < 10 ? '0' + d : (c == 'X' ? 'A' : 'a') + d - 10);
                n++;
                v = v / base;
            }
            if (most >= 0)
                pad = ' ';
            /* The zeros of the precision, and what comes before them. */
            int zeros = most > n ? most - n : 0;
            if (zeros > 0) {
                int len = n + zeros + neg;
                if (!left)
                    emit_padded(k, "", 0, width - len, 0, ' ');
                if (neg)
                    emit(k, '-');
                emit_padded(k, "", 0, zeros, 0, '0');
                while (n > 0)
                    emit(k, digits[--n]);
                if (left)
                    emit_padded(k, "", 0, width - len, 0, ' ');
                continue;
            }
            if (c == 'p') {
                digits[n] = 'x';
                digits[n + 1] = '0';
                n += 2;
            }
            if (neg)
                digits[n++] = '-';
            char out[24];
            for (int i = 0; i < n; i++)
                out[i] = digits[n - 1 - i];
            if (neg && pad == '0' && !left) {
                emit(k, '-');
                emit_padded(k, out + 1, n - 1, width - 1, 0, '0');
            } else {
                emit_padded(k, out, n, width, left, left ? ' ' : pad);
            }
        } else if (c == 'c') {
            char ch = (char)va_arg(ap, int);
            emit_padded(k, &ch, 1, width, left, ' ');
        } else if (c == 's') {
            const char *s = va_arg(ap, const char *);
            if (s == NULL)
                s = "(null)";
            int len = 0;
            while (len != most && s[len] != 0)
                len++;
            emit_padded(k, s, len, width, left, ' ');
        } else {
            emit(k, c);
        }
    }
    return (int)k->len;
}

int vfprintf(FILE *f, const char *fmt, va_list ap) {
    setup();
    struct sink k;
    k.f = f;
    k.s = NULL;
    k.cap = 0;
    k.len = 0;
    return format(&k, fmt, ap);
}

int vsnprintf(char *s, size_t n, const char *fmt, va_list ap) {
    struct sink k;
    k.f = NULL;
    k.s = s;
    k.cap = n;
    k.len = 0;
    int r = format(&k, fmt, ap);
    if (n > 0)
        s[k.len < n ? k.len : n - 1] = 0;
    return r;
}

int printf(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vfprintf(stdout, fmt, ap);
    va_end(ap);
    return r;
}

int fprintf(FILE *f, const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vfprintf(f, fmt, ap);
    va_end(ap);
    return r;
}

int snprintf(char *s, size_t n, const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vsnprintf(s, n, fmt, ap);
    va_end(ap);
    return r;
}

int sprintf(char *s, const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vsnprintf(s, 4096, fmt, ap);
    va_end(ap);
    return r;
}

void perror(const char *s) {
    if (s != NULL && *s) {
        fputs(s, stderr);
        fputs(": ", stderr);
    }
    fputs(strerror(errno), stderr);
    fputc('\n', stderr);
}
