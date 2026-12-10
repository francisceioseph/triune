/* grep: writes the lines of files, or standard input, that hold a string.
   -v writes the others; -c counts them. */
#include <errno.h>
#include <stdio.h>
#include <string.h>

static int invert, counting;

static int holds(const char *line, const char *s) {
    size_t n = strlen(s);
    for (; *line; line++)
        if (strncmp(line, s, n) == 0)
            return 1;
    return n == 0;
}

static long scan(FILE *f, const char *s) {
    char line[512];
    long found = 0;
    while (fgets(line, sizeof line, f) != NULL) {
        if (holds(line, s) != invert) {
            found++;
            if (!counting)
                fputs(line, stdout);
        }
    }
    return found;
}

int main(int argc, char **argv) {
    int i = 1;
    for (; i < argc && argv[i][0] == '-' && argv[i][1]; i++) {
        if (strcmp(argv[i], "-v") == 0)
            invert = 1;
        else if (strcmp(argv[i], "-c") == 0)
            counting = 1;
        else
            break;
    }
    if (i == argc) {
        fprintf(stderr, "usage: grep [-v] [-c] STRING [FILE...]\n");
        return 2;
    }
    const char *s = argv[i];
    i++;
    long found = 0;
    if (i == argc) {
        found = scan(stdin, s);
    } else {
        for (; i < argc; i++) {
            FILE *f = fopen(argv[i], "r");
            if (f == NULL) {
                fprintf(stderr, "grep: %s: %s\n", argv[i], strerror(errno));
                return 2;
            }
            found += scan(f, s);
            fclose(f);
        }
    }
    if (counting)
        printf("%ld\n", found);
    return found > 0 ? 0 : 1;
}
