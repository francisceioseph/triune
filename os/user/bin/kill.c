/* kill: ends processes: kill [-SIGNAL] PID... */
#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    int sig = SIGTERM;
    int i = 1;
    if (argc > 1 && argv[1][0] == '-') {
        sig = atoi(argv[1] + 1);
        i = 2;
    }
    if (i == argc) {
        fprintf(stderr, "usage: kill [-SIGNAL] PID...\n");
        return 2;
    }
    int status = 0;
    for (; i < argc; i++) {
        if (kill(atoi(argv[i]), sig) < 0) {
            fprintf(stderr, "kill: %s: %s\n", argv[i], strerror(errno));
            status = 1;
        }
    }
    return status;
}
