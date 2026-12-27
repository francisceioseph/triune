/* stdio.c: buffered streams and formatted output.

   Standard output is flushed at each new line, standard error at once.
   printf understands the flags - 0 + # and space, a width and a precision,
   each a number or '*', the lengths hh h l ll j z t and L, and the
   conversions d i u x X o c s p a A e E f F g G and %; %lc and %ls write
   wide characters as UTF-8. */
#include <errno.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <utf8.h>
#include <wchar.h>
#include "real.h"
#include "thread.h"
#include "wide.h"

/* How many octets ungetc can give back before any was read. */
#define BACK 8

struct FILE {
    int fd;
    int unbuffered;
    int line;                     /* flush output at each new line */
    int rpos, rlen;               /* read buffer */
    int wlen;                     /* write buffer */
    int eof, err;
    word lock;                    /* of the thread that uses it, as often as depth */
    struct __thread *owner;
    int depth;
    char rbuf[BACK + BUFSIZ];     /* what is read comes after the first BACK */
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

/* A stream belongs to one thread at a time. It may take it again: fputs holds it
   while fputc does. */
void flockfile(FILE *f) {
    if (f->owner != __self()) {
        __lock(&f->lock);
        f->owner = __self();
    }
    f->depth++;
}

int ftrylockfile(FILE *f) {
    if (f->owner != __self()) {
        if (__replace(&f->lock, 0, 1) != 0)
            return -1;
        f->owner = __self();
    }
    f->depth++;
    return 0;
}

void funlockfile(FILE *f) {
    f->depth--;
    if (f->depth == 0) {
        f->owner = NULL;
        __unlock(&f->lock);
    }
}

void __hold_file(FILE *f) {
    if (__threaded)
        flockfile(f);
}

void __release_file(FILE *f) {
    if (__threaded)
        funlockfile(f);
}

void __stdio_ready(void) {
    setup();
}

/* Another thread may have had one of these when this one forked. */
void __stdio_child(void) {
    for (int i = 0; i < 3; i++) {
        if (std_files[i].owner != __self()) {
            std_files[i].lock = 0;
            std_files[i].owner = NULL;
            std_files[i].depth = 0;
        }
    }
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
    f->lock = 0;
    f->owner = NULL;
    f->depth = 0;
    return f;
}

static int write_out(FILE *f) {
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

int fflush(FILE *f) {
    setup();
    if (f == NULL) {
        fflush(stdout);
        return fflush(stderr);
    }
    __hold_file(f);
    int r = write_out(f);
    __release_file(f);
    return r;
}

int fclose(FILE *f) {
    int r = fflush(f);
    if (close(f->fd) < 0)
        r = EOF;
    if (f != stdin && f != stdout && f != stderr)
        free(f);
    return r;
}

int getc_unlocked(FILE *f) {
    setup();
    if (f == stdin)
        fflush(stdout);
    if (f->rpos == f->rlen) {
        if (f->eof)
            return EOF;
        ssize_t n = read(f->fd, f->rbuf + BACK, BUFSIZ);
        if (n <= 0) {
            if (n < 0)
                f->err = 1;
            else
                f->eof = 1;
            return EOF;
        }
        f->rpos = BACK;
        f->rlen = BACK + (int)n;
    }
    unsigned char c = (unsigned char)f->rbuf[f->rpos];
    f->rpos++;
    return c;
}

int fgetc(FILE *f) {
    if (!__threaded)
        return getc_unlocked(f);
    flockfile(f);
    int c = getc_unlocked(f);
    funlockfile(f);
    return c;
}

static int ungetc_held(int c, FILE *f) {
    setup();
    if (f->rpos == f->rlen)
        f->rpos = f->rlen = BACK;
    if (c == EOF || f->rpos == 0)
        return EOF;
    f->rpos--;
    f->rbuf[f->rpos] = (char)c;
    f->eof = 0;
    return (unsigned char)c;
}

int ungetc(int c, FILE *f) {
    __hold_file(f);
    int r = ungetc_held(c, f);
    __release_file(f);
    return r;
}

int getc(FILE *f) {
    return fgetc(f);
}

int getchar_unlocked(void) {
    return getc_unlocked(stdin);
}

int getchar(void) {
    return fgetc(stdin);
}

static char *fgets_held(char *s, int n, FILE *f) {
    int i = 0;
    while (i < n - 1) {
        int c = getc_unlocked(f);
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

char *fgets(char *s, int n, FILE *f) {
    __hold_file(f);
    char *r = fgets_held(s, n, f);
    __release_file(f);
    return r;
}

/* Reads a line of any length into *line, a block of *cap octets from malloc,
   or NULL, which grows as needed. Returns its length, or −1 at the end. */
static ssize_t getline_held(char **line, size_t *cap, FILE *f) {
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
        int c = getc_unlocked(f);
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

ssize_t getline(char **line, size_t *cap, FILE *f) {
    __hold_file(f);
    ssize_t r = getline_held(line, cap, f);
    __release_file(f);
    return r;
}

int putc_unlocked(int c, FILE *f) {
    setup();
    f->wbuf[f->wlen] = (char)c;
    f->wlen++;
    if (f->unbuffered || f->wlen == BUFSIZ || (f->line && c == '\n'))
        if (write_out(f) == EOF)
            return EOF;
    return (unsigned char)c;
}

int fputc(int c, FILE *f) {
    if (!__threaded)
        return putc_unlocked(c, f);
    flockfile(f);
    int r = putc_unlocked(c, f);
    funlockfile(f);
    return r;
}

int putc(int c, FILE *f) {
    return fputc(c, f);
}

int putchar_unlocked(int c) {
    return putc_unlocked(c, stdout);
}

int putchar(int c) {
    return fputc(c, stdout);
}

static int fputs_held(const char *s, FILE *f) {
    while (*s) {
        if (putc_unlocked((unsigned char)*s, f) == EOF)
            return EOF;
        s++;
    }
    return 0;
}

int fputs(const char *s, FILE *f) {
    __hold_file(f);
    int r = fputs_held(s, f);
    __release_file(f);
    return r;
}

int puts(const char *s) {
    __hold_file(stdout);
    int r = fputs(s, stdout);
    if (r != EOF)
        r = fputc('\n', stdout);
    __release_file(stdout);
    return r;
}

static size_t fread_held(void *p, size_t size, size_t n, FILE *f) {
    char *d = p;
    size_t total = size * n;
    size_t i = 0;
    for (; i < total; i++) {
        int c = getc_unlocked(f);
        if (c == EOF)
            break;
        d[i] = (char)c;
    }
    return size == 0 ? 0 : i / size;
}

size_t fread(void *p, size_t size, size_t n, FILE *f) {
    __hold_file(f);
    size_t r = fread_held(p, size, n, f);
    __release_file(f);
    return r;
}

static size_t fwrite_held(const void *p, size_t size, size_t n, FILE *f) {
    const char *s = p;
    size_t total = size * n;
    for (size_t i = 0; i < total; i++) {
        if (putc_unlocked((unsigned char)s[i], f) == EOF)
            return size == 0 ? 0 : i / size;
    }
    return n;
}

size_t fwrite(const void *p, size_t size, size_t n, FILE *f) {
    __hold_file(f);
    size_t r = fwrite_held(p, size, n, f);
    __release_file(f);
    return r;
}

int feof(FILE *f) {
    return f->eof;
}

int ferror(FILE *f) {
    return f->err;
}

void __set_error(FILE *f) {
    f->err = 1;
}

void clearerr(FILE *f) {
    f->eof = 0;
    f->err = 0;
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
    int wide;                     /* widths are of characters: this is wprintf */
    int bad;                      /* a wide character was none */
};

static void emit(struct sink *k, char c) {
    if (k->f != NULL) {
        putc_unlocked((unsigned char)c, k->f);
    } else if (k->len + 1 < k->cap) {
        k->s[k->len] = c;
    }
    k->len++;
}

static void repeat(struct sink *k, char c, int n) {
    for (; n > 0; n--)
        emit(k, c);
}

static void emit_all(struct sink *k, const char *s, int n) {
    for (int i = 0; i < n; i++)
        emit(k, s[i]);
}

/* What stands between a '%' and the letter of its conversion. */
struct spec {
    char left, zero, plus, space, alternate; /* the flags - 0 + space # */
    int width;
    int precision; /* or -1 */
};

/* A text of len octets in its width. */
static void emit_text(struct sink *k, const struct spec *f, const char *s, int len) {
    int blanks = f->width - (k->wide ? utf8_count(s, len) : len);
    if (!f->left)
        repeat(k, ' ', blanks);
    emit_all(k, s, len);
    if (f->left)
        repeat(k, ' ', blanks);
}

/* A wide string in its width, of which the precision takes whole characters. */
static void emit_wide(struct sink *k, const struct spec *f, const wchar_t *s) {
    int octets = 0, chars = 0;
    size_t length;
    char one[4];
    while ((chars != f->precision || !k->wide) && s[chars] != 0) {
        length = wcrtomb(one, s[chars], NULL);
        if (length == (size_t)-1) {
            k->bad = 1;
            return;
        }
        if (!k->wide && f->precision >= 0 && octets + (int)length > f->precision)
            break;
        octets += (int)length;
        chars++;
    }
    int blanks = f->width - (k->wide ? chars : octets);
    if (!f->left)
        repeat(k, ' ', blanks);
    for (int i = 0; i < chars; i++) {
        length = wcrtomb(one, s[i], NULL);
        emit_all(k, one, (int)length);
    }
    if (f->left)
        repeat(k, ' ', blanks);
}

/* A number: spaces, a prefix, and zeros if the flag asks for them; the
   caller writes a body of len octets, and then end_number. */
static void begin_number(struct sink *k, const struct spec *f, const char *prefix, int len) {
    int fill = f->width - (int)strlen(prefix) - len;
    if (!f->left && !f->zero)
        repeat(k, ' ', fill);
    emit_all(k, prefix, (int)strlen(prefix));
    if (!f->left && f->zero)
        repeat(k, '0', fill);
}

static void end_number(struct sink *k, const struct spec *f, const char *prefix, int len) {
    if (f->left)
        repeat(k, ' ', f->width - (int)strlen(prefix) - len);
}

/* The sign of a number, or what the flags put in its place. */
static char *sign(char *to, const struct spec *f, int neg) {
    if (neg || f->plus || f->space)
        *to++ = neg ? '-' : f->plus ? '+' : ' ';
    return to;
}

static void emit_integer(struct sink *k, struct spec *f, char c, unsigned long v, int neg) {
    char digits[24], prefix[4], *p = prefix;
    unsigned long base = c == 'x' || c == 'X' || c == 'p' ? 16 : c == 'o' ? 8 : 10;
    if (c == 'd' || c == 'i')
        p = sign(p, f, neg);
    if (c == 'p' || (base == 16 && f->alternate && v != 0)) {
        *p++ = '0';
        *p++ = c == 'X' ? 'X' : 'x';
    }
    *p = 0;
    int n = (int)sizeof digits;
    while (v != 0 || (n == (int)sizeof digits && f->precision != 0)) {
        unsigned long rest = v / base, d = v - rest * base;
        digits[--n] = (char)(d < 10 ? '0' + d : (c == 'X' ? 'A' : 'a') + d - 10);
        v = rest;
    }
    int len = (int)sizeof digits - n;
    /* The zeros of the precision, instead of those of the width. */
    int zeros = f->precision > len ? f->precision - len : 0;
    if (c == 'o' && f->alternate && zeros == 0 && (len == 0 || digits[n] != '0'))
        zeros = 1;
    if (f->precision >= 0)
        f->zero = 0;
    begin_number(k, f, prefix, len + zeros);
    repeat(k, '0', zeros);
    emit_all(k, digits + n, len);
    end_number(k, f, prefix, len + zeros);
}

/* The hexadecimal digits of v, which is finite and not below 0: the first
   one is its whole part. Returns the exponent of 2. */
static int hexadecimal(double v, char *digits, int *n, int precision, int capital) {
    union real r;
    r.d = v;
    int e = (int)(r.u >> 52);
    unsigned long m = r.u & 0xffffffffffffful;
    if (e != 0)
        m |= 1ul << 52;
    else if (m != 0)
        e = 1;
    if (precision >= 0 && precision < 13) {
        int drop = 52 - 4 * precision;
        unsigned long rest = m & ((1ul << drop) - 1), half = 1ul << (drop - 1);
        m >>= drop;
        if (rest > half || (rest == half && (m & 1)))
            m++;
        m <<= drop;
    }
    *n = 14;
    for (int i = 0; i < 14; i++) {
        int d = (int)(m >> (52 - 4 * i)) & 15;
        digits[i] = (char)(d < 10 ? '0' + d : (capital ? 'A' : 'a') + d - 10);
    }
    while (*n > 1 && digits[*n - 1] == '0')
        --*n;
    return r.u == 0 ? 0 : e - 1023;
}

static void emit_digits(struct sink *k, const char *digits, int n, int from, int to) {
    for (int i = from; i < to; i++)
        emit(k, i >= 0 && i < n ? digits[i] : '0');
}

static void emit_real(struct sink *k, struct spec *f, char c, double v) {
    char digits[REAL_DIGITS], prefix[4], tail[8];
    int capital = c >= 'A' && c <= 'Z';
    if (capital)
        c = (char)(c - 'A' + 'a');
    union real r;
    r.d = v;
    char *p = sign(prefix, f, r.u >> 63 != 0);
    *p = 0;
    r.u &= ~(1ul << 63);
    if (r.u >= 0x7ff0000000000000ul) {
        const char *name = r.u > 0x7ff0000000000000ul ? (capital ? "NAN" : "nan")
                                                      : (capital ? "INF" : "inf");
        f->zero = 0;
        begin_number(k, f, prefix, 3);
        emit_all(k, name, 3);
        end_number(k, f, prefix, 3);
        return;
    }
    /* `point` digits before the point and `places` after it; the exponent
       that the tail says. */
    int n, point = 0, places = f->precision, e = 0, power = c != 'f';
    if (c == 'a') {
        e = hexadecimal(r.d, digits, &n, places, capital);
        point = 1;
        if (places < 0)
            places = n - 1;
        *p++ = '0';
        *p++ = capital ? 'X' : 'x';
        *p = 0;
    } else {
        if (places < 0)
            places = 6;
        if (c == 'g' && places == 0)
            places = 1;
        n = __digits(r.d, digits, &point);
        n = __round_digits(digits, n, &point, c == 'f' ? point + places : places + (c == 'e'));
        /* The exponent if one digit is to stand before the point. */
        e = n > 0 ? point - 1 : 0;
        if (c == 'g') {
            power = e < -4 || e >= places;
            places -= power ? 1 : e + 1;
            if (n == 0)
                point = 1;
            int have = power ? n - 1 : n - point;
            if (!f->alternate && places > have)
                places = have > 0 ? have : 0;
        }
        if (power)
            point = 1;
        if (n == 0)
            point = 1;
    }
    int t = 0;
    if (power) {
        unsigned x = (unsigned)(e < 0 ? -e : e);
        tail[t++] = c == 'a' ? 'p' : 'e';
        if (capital)
            tail[0] = (char)(tail[0] - 'a' + 'A');
        tail[t++] = e < 0 ? '-' : '+';
        if (x >= 1000)
            tail[t++] = (char)('0' + x / 1000);
        if (x >= 100)
            tail[t++] = (char)('0' + x / 100 % 10);
        if (x >= 10 || c != 'a')
            tail[t++] = (char)('0' + x / 10 % 10);
        tail[t++] = (char)('0' + x % 10);
    }
    int whole = point > 0 ? point : 1, dot = places > 0 || f->alternate;
    int len = whole + dot + places + t;
    begin_number(k, f, prefix, len);
    emit_digits(k, digits, n, point - whole, point);
    if (dot)
        emit(k, '.');
    emit_digits(k, digits, n, point, point + places);
    emit_all(k, tail, t);
    end_number(k, f, prefix, len);
}

/* A number of the format, or the next argument for '*'. */
static int amount(const char **fmt, va_list *ap) {
    int v = 0;
    if (**fmt == '*') {
        ++*fmt;
        return va_arg(*ap, int);
    }
    for (; **fmt >= '0' && **fmt <= '9'; ++*fmt)
        v = v * 10 + (**fmt - '0');
    return v;
}

static int format(struct sink *k, const char *fmt, va_list args) {
    va_list ap;
    va_copy(ap, args);
    for (; *fmt; fmt++) {
        if (*fmt != '%') {
            emit(k, *fmt);
            continue;
        }
        fmt++;
        struct spec f;
        f.left = f.zero = f.plus = f.space = f.alternate = 0;
        f.precision = -1;
        for (;; fmt++) {
            if (*fmt == '-')
                f.left = 1;
            else if (*fmt == '0')
                f.zero = 1;
            else if (*fmt == '+')
                f.plus = 1;
            else if (*fmt == ' ')
                f.space = 1;
            else if (*fmt == '#')
                f.alternate = 1;
            else
                break;
        }
        f.width = amount(&fmt, &ap);
        if (f.width < 0) {
            f.left = 1;
            f.width = -f.width;
        }
        if (*fmt == '.') {
            fmt++;
            f.precision = amount(&fmt, &ap);
            if (f.precision < 0)
                f.precision = -1;
        }
        /* The length: -2 for hh, -1 for h, 0, or 1 for a long. 'z' and 't'
           are the width of an int (ADR-0050), and a long double is a
           double. */
        int length = 0;
        for (;; fmt++) {
            if (*fmt == 'h')
                length--;
            else if (*fmt == 'l' || *fmt == 'j')
                length = 1;
            else if (*fmt != 'z' && *fmt != 't' && *fmt != 'L')
                break;
        }
        char c = *fmt;
        switch (c) {
        case 0:
            fmt--;                /* a '%' at the end writes nothing */
            break;
        case 'd': case 'i': {
            long v = length > 0 ? va_arg(ap, long) : (long)va_arg(ap, int);
            if (length < 0)
                v = length == -1 ? (long)(short)v : (long)(signed char)v;
            emit_integer(k, &f, c, v < 0 ? 0 - (unsigned long)v : (unsigned long)v, v < 0);
            break;
        }
        case 'u': case 'x': case 'X': case 'o': {
            unsigned long v = length > 0 ? va_arg(ap, unsigned long)
                                         : (unsigned long)va_arg(ap, unsigned int);
            if (length < 0)
                v &= length == -1 ? 0xffff : 0xff;
            emit_integer(k, &f, c, v, 0);
            break;
        }
        case 'p':
            emit_integer(k, &f, c, (unsigned long)va_arg(ap, void *), 0);
            break;
        case 'a': case 'A': case 'e': case 'E': case 'f': case 'F': case 'g': case 'G':
            emit_real(k, &f, c, va_arg(ap, double));
            break;
        case 'c': {
            if (length > 0) {
                char one[4];
                size_t n = wcrtomb(one, va_arg(ap, wint_t), NULL);
                if (n == (size_t)-1)
                    k->bad = 1;
                else
                    emit_text(k, &f, one, (int)n);
                break;
            }
            char ch = (char)va_arg(ap, int);
            emit_text(k, &f, &ch, 1);
            break;
        }
        case 's': {
            if (length > 0) {
                const wchar_t *w = va_arg(ap, const wchar_t *);
                emit_wide(k, &f, w == NULL ? L"(null)" : w);
                break;
            }
            const char *s = va_arg(ap, const char *);
            if (s == NULL)
                s = "(null)";
            int len = 0;
            if (k->wide && f.precision >= 0)
                len = utf8_offset(s, (int)strlen(s), f.precision);
            else
                while (len != f.precision && s[len] != 0)
                    len++;
            emit_text(k, &f, s, len);
            break;
        }
        default:
            emit(k, c);
        }
    }
    va_end(ap);
    if (k->bad) {
        errno = EILSEQ;
        return -1;
    }
    return (int)k->len;
}

int vfprintf(FILE *f, const char *fmt, va_list ap) {
    setup();
    struct sink k = {.f = f};
    __hold_file(f);
    int r = format(&k, fmt, ap);
    __release_file(f);
    return r;
}

static int format_string(char *s, size_t n, const char *fmt, va_list ap, int wide) {
    struct sink k = {.s = s, .cap = n, .wide = wide};
    int r = format(&k, fmt, ap);
    if (n > 0)
        s[k.len < n ? k.len : n - 1] = 0;
    return r;
}

int vsnprintf(char *s, size_t n, const char *fmt, va_list ap) {
    return format_string(s, n, fmt, ap, 0);
}

int __wide_format(char *s, size_t n, const char *fmt, va_list ap) {
    return format_string(s, n, fmt, ap, 1);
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
    __hold_file(stderr);
    if (s != NULL && *s) {
        fputs(s, stderr);
        fputs(": ", stderr);
    }
    fputs(strerror(errno), stderr);
    fputc('\n', stderr);
    __release_file(stderr);
}
