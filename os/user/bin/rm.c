/* rm: removes files; with -d, empty directories too. */
#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

int main(int argc, char **argv) {
    int dirs = 0;
    int i = 1;
    if (argc > 1 && strcmp(argv[1], "-d") == 0) {
        dirs = 1;
        i = 2;
    }
    if (i == argc) {
        fprintf(stderr, "usage: rm [-d] FILE...\n");
        return 2;
    }
    int status = 0;
    for (; i < argc; i++) {
        struct stat st;
        int r;
        if (dirs && stat(argv[i], &st) == 0 && S_ISDIR(st.st_mode))
            r = rmdir(argv[i]);
        else
            r = unlink(argv[i]);
        if (r < 0) {
            fprintf(stderr, "rm: %s: %s\n", argv[i], strerror(errno));
            status = 1;
        }
    }
    return status;
}
