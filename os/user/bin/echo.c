/* echo: writes its arguments, separated by spaces, and a new line. */
#include <stdio.h>
#include <string.h>

int main(int argc, char **argv) {
    int newline = 1;
    int i = 1;
    if (argc > 1 && strcmp(argv[1], "-n") == 0) {
        newline = 0;
        i = 2;
    }
    for (int first = i; i < argc; i++) {
        if (i > first)
            putchar(' ');
        fputs(argv[i], stdout);
    }
    if (newline)
        putchar('\n');
    return 0;
}
