/* getopt.c: the options of a command line, as POSIX.1-2017 defines getopt. */
#include <getopt.h>
#include <stdio.h>
#include <string.h>

char *optarg;
int optind = 1, opterr = 1, optopt;

/* Where the next letter is in argv[optind], or 0 at its start. */
static int at;

/* Says what is wrong with the option, unless opterr is 0. */
static void complain(const char *program, const char *what) {
    if (opterr)
        fprintf(stderr, "%s: %s -- '%c'\n", program, what, optopt);
}

int getopt(int argc, char *const argv[], const char *options) {
    if (at == 0) {
        if (optind >= argc || argv[optind] == NULL || argv[optind][0] != '-' || argv[optind][1] == 0)
            return -1;
        if (strcmp(argv[optind], "--") == 0) {
            optind++;
            return -1;
        }
        at = 1;
    }
    const char *word = argv[optind];
    optopt = (unsigned char)word[at];
    at++;
    const char *known = optopt == ':' ? NULL : strchr(options, optopt);
    int last = word[at] == 0;
    if (last) {
        optind++;
        /* at stays for the argument below. */
    }
    if (known == NULL) {
        if (last)
            at = 0;
        if (options[0] != ':')
            complain(argv[0], "invalid option");
        return '?';
    }
    if (known[1] != ':') {
        if (last)
            at = 0;
        return optopt;
    }
    if (!last) {
        optarg = (char *)word + at;
        optind++;
    } else if (optind < argc) {
        optarg = argv[optind];
        optind++;
    } else {
        at = 0;
        if (options[0] == ':')
            return ':';
        complain(argv[0], "option requires an argument");
        return '?';
    }
    at = 0;
    return optopt;
}
