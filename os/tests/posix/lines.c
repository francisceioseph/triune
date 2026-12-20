/* The precision of printf, getline, strstr and atexit (ADR-0073). Its output
   must be what the C library of Linux gives:

       cc -w -o lines os/tests/posix/lines.c && ./lines > os/tests/posix/lines.out */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/time.h>
#include <unistd.h>

static void find(const char *s, const char *part) {
    char *p = strstr(s, part);
    printf("'%s' in '%s': %d\n", part, s, p == NULL ? -1 : (int)(p - s));
}

static void first(void) {
    printf("first registered, last called\n");
}

static void second(void) {
    printf("second\n");
}

int main(void) {
    printf("[%.3s] [%.20s] [%.0s] [%.s] [%10.3s] [%-10.3s] [%.*s] [%*s] [%-*s] [%*s]\n", "abcdef", "abc", "abc",
           "abc", "abcdef", "abcdef", 2, "abcdef", 6, "abc", 6, "abc", -6, "abc");
    char open[3] = {'x', 'y', 'z'};
    printf("[%.3s]\n", open);
    printf("[%.5d] [%.5d] [%8.5d] [%-8.5d] [%08.5d] [%.0d] [%.0d] [%5.0d] [%.1d]\n", 42, -42, 42, -42, 42, 0, 7, 0, 0);
    printf("[%.8x] [%10.4lx] [%.3u] [%.*d] [%.*d] [%.3ld] [%5.1d]\n", 48879, 255L, 7, 4, 12, -1, 12, 123456L, 1234567);
    printf("[%05d] [%-5d] [%5c] [%%] [%x]\n", -42, 42, 'c', 0);
    char buf[8];
    printf("%d", snprintf(buf, sizeof buf, "%.20s - %d", "kilo.c", 12));
    printf(" [%s]\n", buf);

    find("hello world", "o w");
    find("aaab", "aab");
    find("abc", "");
    find("", "a");
    find("abc", "abcd");
    find("abab", "b");

    FILE *f = fopen("lines.tmp", "w");
    fputs("one\n\n", f);
    for (int i = 0; i < 300; i++)
        fputc('a' + i % 26, f);
    fputs("\nlast, without a new line", f);
    fclose(f);
    f = fopen("lines.tmp", "r");
    char *line = NULL;
    size_t cap = 0;
    ssize_t n;
    while ((n = getline(&line, &cap, f)) != -1)
        printf("%d %d %.10s\n", (int)n, (int)(cap > (size_t)n), line);
    printf("the end: %d\n", feof(f) != 0);
    free(line);
    fclose(f);
    unlink("lines.tmp");

    struct timeval tv;
    printf("%d %d\n", gettimeofday(&tv, NULL), tv.tv_usec >= 0 && tv.tv_usec < 1000000);
    atexit(first);
    atexit(second);
    return 3;
}
