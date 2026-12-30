/* memstream.h: what stdio.c knows of streams in memory (memstream.c): only the
   addresses of these functions, so that a program without them does not carry them. */
#ifndef _MEMSTREAM_H
#define _MEMSTREAM_H
#include <stdio.h>
#include <wchar.h>

/* size octets at at; or a text that grows, whose address and length go where text, or
   wide if it is of characters, and length say. */
struct memory {
    ssize_t (*read)(struct memory *m, char *to, size_t n);
    ssize_t (*write)(struct memory *m, const char *from, size_t n);
    off_t (*seek)(struct memory *m, off_t at, int whence);
    int (*tell)(struct memory *m); /* tells the program what the text is by now */
    void (*close)(struct memory *m);
    char *at;
    size_t size, end, place;
    int append, zero, ours;       /* write at the end; put a 0 after it; free at */
    int grows;
    char **text;
    wchar_t **wide;
    size_t *length;
};

/* A stream of m, which is from malloc; one_way is 1 only to read, -1 only to write. */
FILE *__memory_stream(struct memory *m, int one_way, int wide);
#endif
