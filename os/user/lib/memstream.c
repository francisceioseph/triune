/* memstream.c: streams in memory: fmemopen, open_memstream and open_wmemstream. */
#include <errno.h>
#include <stdlib.h>
#include <string.h>
#include <utf8.h>
#include "memstream.h"

/* A text that grows holds its place at least, and a 0 of four octets after it. */
static int room(struct memory *m, size_t n) {
    if (n + 4 <= m->size)
        return 1;
    size_t more = n + 4 > 2 * m->size ? n + 4 : 2 * m->size;
    char *p = realloc(m->at, more);
    if (p == NULL)
        return 0;
    memset(p + m->size, 0, more - m->size);
    m->at = p;
    m->size = more;
    return 1;
}

static ssize_t memory_write(struct memory *m, const char *from, size_t n) {
    if (m->append)
        m->place = m->end;
    if (m->grows) {
        if (!room(m, m->place + n))
            return -1;
    } else if (n > m->size - m->place) {
        n = m->size - m->place;
        if (n == 0) {
            errno = ENOSPC;
            return -1;
        }
    }
    memcpy(m->at + m->place, from, n);
    m->place += n;
    if (m->place > m->end) {
        m->end = m->place;
        if (m->zero && m->end < m->size)
            m->at[m->end] = 0;
    }
    return (ssize_t)n;
}

/* Tells the program where its text is, and its length up to the place. */
static int memory_tell(struct memory *m) {
    if (m->text != NULL) {
        if (!room(m, m->end))
            return EOF;
        *m->text = m->at;
        *m->length = m->end < m->place ? m->end : m->place;
    }
    if (m->wide != NULL) {
        size_t n = 0;
        wchar_t *p = realloc(*m->wide, (m->end + 1) * sizeof(wchar_t));
        if (p == NULL)
            return EOF;
        *m->wide = p;
        for (size_t i = 0; i < m->end;) {
            int c;
            i += (size_t)utf8_get(m->at + i, (long)(m->end - i), &c);
            p[n++] = c;
        }
        p[n] = 0;
        *m->length = n;
    }
    return 0;
}

static ssize_t memory_read(struct memory *m, char *to, size_t n) {
    if (m->place >= m->end)
        return 0;
    if (n > m->end - m->place)
        n = m->end - m->place;
    memcpy(to, m->at + m->place, n);
    m->place += n;
    return (ssize_t)n;
}

static off_t memory_seek(struct memory *m, off_t at, int whence) {
    if (whence == SEEK_CUR)
        at += (off_t)m->place;
    else if (whence == SEEK_END)
        at += (off_t)m->end;
    if (at < 0 || (!m->grows && at > (off_t)m->size)) {
        errno = EINVAL;
        return -1;
    }
    m->place = (size_t)at;
    return at;
}

static void memory_close(struct memory *m) {
    if (m->ours)
        free(m->at);
    free(m);
}

static FILE *in_memory(const struct memory *as, int one_way) {
    struct memory *m = malloc(sizeof *m);
    if (m == NULL)
        return NULL;
    *m = *as;
    m->read = memory_read;
    m->write = memory_write;
    m->seek = memory_seek;
    m->tell = memory_tell;
    m->close = memory_close;
    m->grows = m->text != NULL || m->wide != NULL;
    FILE *f = __memory_stream(m, one_way, m->wide != NULL);
    if (f == NULL)
        free(m);
    else
        memory_tell(m);
    return f;
}

FILE *fmemopen(void *buf, size_t size, const char *mode) {
    if (*mode == 0 || strchr("rwa", *mode) == NULL) {
        errno = EINVAL;
        return NULL;
    }
    struct memory m;
    memset(&m, 0, sizeof m);
    m.ours = buf == NULL;
    m.at = buf == NULL ? calloc(size + 1, 1) : buf;
    if (m.at == NULL)
        return NULL;
    m.size = size;
    m.append = mode[0] == 'a';
    m.zero = strchr(mode, 'b') == NULL;
    if (mode[0] == 'r')
        m.end = size;
    else if (mode[0] == 'a')
        m.place = m.end = strnlen(m.at, size);
    else if (size > 0)
        m.at[0] = 0;
    FILE *f = in_memory(&m, strchr(mode, '+') != NULL ? 0 : mode[0] == 'r' ? 1 : -1);
    if (f == NULL && m.ours)
        free(m.at);
    return f;
}

static FILE *growing(char **text, wchar_t **wide, size_t *n) {
    struct memory m;
    memset(&m, 0, sizeof m);
    m.text = text;
    m.wide = wide;
    m.length = n;
    m.ours = wide != NULL;
    if (wide != NULL)
        *wide = NULL;
    if (!room(&m, 60))
        return NULL;
    FILE *f = in_memory(&m, -1);
    if (f == NULL) {
        free(m.at);
        return NULL;
    }
    return f;
}

FILE *open_memstream(char **text, size_t *n) {
    return growing(text, NULL, n);
}

FILE *open_wmemstream(wchar_t **text, size_t *n) {
    return growing(NULL, text, n);
}

