/* hello: prints a greeting and its arguments. */
#include <stdio.h>
#include <unistd.h>

int main(int argc, char **argv) {
    printf("hello from Triune OS, pid %d\n", getpid());
    for (int i = 0; i < argc; i++)
        printf("argv[%d] = %s\n", i, argv[i]);
    return 0;
}
