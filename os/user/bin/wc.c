/* wc: counts the lines, words and octets of files or standard input.
   -l, -w and -c choose which counts to show. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static long tl, tw, tc;
static int show_l = 1, show_w = 1, show_c = 1;

static void counts(long l, long w, long c) {
    const char *sep = "";
    if (show_l) {
        printf("%s%7ld", sep, l);
        sep = " ";
    }
    if (show_w) {
        printf("%s%7ld", sep, w);
        sep = " ";
    }
    if (show_c)
        printf("%s%7ld", sep, c);
}

static int count(int fd, const char *name) {
    char buf[512];
    long l = 0, w = 0, c = 0;
    int inword = 0;
    long n;
    while ((n = read(fd, buf, sizeof buf)) > 0) {
        for (long i = 0; i < n; i++) {
            char ch = buf[i];
            c++;
            if (ch == '\n')
                l++;
            if (ch == ' ' || ch == '\n' || ch == '\t') {
                inword = 0;
            } else if (!inword) {
                inword = 1;
                w++;
            }
        }
    }
    if (n < 0) {
        fprintf(stderr, "wc: %s: %s\n", name, strerror(errno));
        return 1;
    }
    counts(l, w, c);
    if (name != NULL)
        printf(" %s", name);
    printf("\n");
    tl += l;
    tw += w;
    tc += c;
    return 0;
}

int main(int argc, char **argv) {
    int first = 1;
    if (argc > 1 && argv[1][0] == '-') {
        show_l = show_w = show_c = 0;
        for (char *f = argv[1] + 1; *f; f++) {
            if (*f == 'l')
                show_l = 1;
            else if (*f == 'w')
                show_w = 1;
            else if (*f == 'c')
                show_c = 1;
            else {
                fprintf(stderr, "wc: unknown option -%c\n", *f);
                return 2;
            }
        }
        first = 2;
    }
    if (argc <= first)
        return count(0, NULL);
    int status = 0;
    for (int i = first; i < argc; i++) {
        int fd = open(argv[i], O_RDONLY);
        if (fd < 0) {
            fprintf(stderr, "wc: %s: %s\n", argv[i], strerror(errno));
            status = 1;
            continue;
        }
        status |= count(fd, argv[i]);
        close(fd);
    }
    if (argc - first > 1) {
        counts(tl, tw, tc);
        printf(" total\n");
    }
    return status;
}
