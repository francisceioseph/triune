/* <stdio.h>: buffered streams over file descriptors. */
#ifndef _STDIO_H
#define _STDIO_H
#include <stddef.h>
#include <stdarg.h>
#include <sys/types.h>
#define EOF (-1)
#define BUFSIZ 512
#define FOPEN_MAX 16
#define FILENAME_MAX 1024
#define L_tmpnam 20
#define TMP_MAX 10000
#define _IOFBF 0
#define _IOLBF 1
#define _IONBF 2
#ifndef SEEK_SET
#define SEEK_SET 0
#define SEEK_CUR 1
#define SEEK_END 2
#endif
#define P_tmpdir "/tmp"
typedef struct FILE FILE;
typedef struct { off_t __offset; } fpos_t;
extern FILE *stdin;
extern FILE *stdout;
extern FILE *stderr;
FILE *fopen(const char *path, const char *mode);
FILE *fdopen(int fd, const char *mode);
FILE *freopen(const char *path, const char *mode, FILE *f);
int fclose(FILE *f);
/* A stream uses its own buffer, whatever buffer it is given. */
int setvbuf(FILE *f, char *buffer, int mode, size_t size);
void setbuf(FILE *f, char *buffer);
FILE *tmpfile(void);
char *tmpnam(char *name);
int fseek(FILE *f, long offset, int whence);
int fseeko(FILE *f, off_t offset, int whence);
long ftell(FILE *f);
off_t ftello(FILE *f);
void rewind(FILE *f);
int fgetpos(FILE *f, fpos_t *at);
int fsetpos(FILE *f, const fpos_t *at);
FILE *popen(const char *command, const char *mode);
int pclose(FILE *f);
int rename(const char *old, const char *new);
int renameat(int olddir, const char *old, int newdir, const char *new);
int remove(const char *path);
int fflush(FILE *f);
/* A stream belongs to the thread that locks it until it unlocks it as often. */
void flockfile(FILE *f);
int ftrylockfile(FILE *f);
void funlockfile(FILE *f);
int getc_unlocked(FILE *f);
int getchar_unlocked(void);
int putc_unlocked(int c, FILE *f);
int putchar_unlocked(int c);
int fgetc(FILE *f);
int getc(FILE *f);
int getchar(void);
int ungetc(int c, FILE *f);
char *fgets(char *s, int n, FILE *f);
ssize_t getline(char **line, size_t *cap, FILE *f);
int fputc(int c, FILE *f);
int putc(int c, FILE *f);
int putchar(int c);
int fputs(const char *s, FILE *f);
int puts(const char *s);
size_t fread(void *p, size_t size, size_t n, FILE *f);
size_t fwrite(const void *p, size_t size, size_t n, FILE *f);
int feof(FILE *f);
int ferror(FILE *f);
void clearerr(FILE *f);
int fileno(FILE *f);
int printf(const char *fmt, ...);
int fprintf(FILE *f, const char *fmt, ...);
int sprintf(char *s, const char *fmt, ...);
int snprintf(char *s, size_t n, const char *fmt, ...);
int vfprintf(FILE *f, const char *fmt, va_list ap);
int vsnprintf(char *s, size_t n, const char *fmt, va_list ap);
int sscanf(const char *s, const char *fmt, ...);
int vsscanf(const char *s, const char *fmt, va_list ap);
void perror(const char *s);
ssize_t getdelim(char **line, size_t *cap, int delimiter, FILE *f);
int dprintf(int fd, const char *fmt, ...);
int asprintf(char **s, const char *fmt, ...);
int vprintf(const char *fmt, va_list ap);
int vsprintf(char *s, const char *fmt, va_list ap);
int vdprintf(int fd, const char *fmt, va_list ap);
int vasprintf(char **s, const char *fmt, va_list ap);
int scanf(const char *fmt, ...);
int fscanf(FILE *f, const char *fmt, ...);
int vscanf(const char *fmt, va_list ap);
int vfscanf(FILE *f, const char *fmt, va_list ap);
/* Streams in memory: size octets at buf, and a text that grows, which *text and *n
   have when it is flushed or closed. */
FILE *fmemopen(void *buf, size_t size, const char *mode);
FILE *open_memstream(char **text, size_t *n);
#define L_ctermid 9
char *ctermid(char *name);
#endif
