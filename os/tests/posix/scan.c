/* strtol, strtoul, sscanf, getopt and setjmp (ADR-0073). Its output must be
   what the C library of Linux gives:

       cc -w -o scan os/tests/posix/scan.c && POSIXLY_CORRECT=1 ./scan > os/tests/posix/scan.out */
#include <errno.h>
#include <getopt.h>
#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void numbers(const char *s, int base) {
    char *end;
    errno = 0;
    long v = strtol(s, &end, base);
    int e = errno;
    errno = 0;
    unsigned long u = strtoul(s, NULL, base);
    printf("%s in %d: %ld %d, %lu %d, rest '%s'\n", s, base, v, e, u, errno, end);
}

static jmp_buf env;
static volatile int count;

static void deep(int n) {
    if (n == 0)
        longjmp(env, count);
    deep(n - 1);
    count = -1;
}

/* Many values live over the calls, so that they are in saved registers. */
static int jumps(int a, int b, int c, int d) {
    int e = a * b, f = b * c, g = c * d, h = a + d;
    volatile int turns = 0;
    int r = setjmp(env);
    turns++;
    printf("setjmp gave %d: %d %d %d %d %d %d %d %d, turn %d\n", r, a, b, c, d, e, f, g, h, turns);
    if (r < 3) {
        count = r == 0 ? 0 : r + 1;
        deep(20);
    }
    return turns;
}

static void options(int argc, char **argv) {
    int c;
    optind = 1;
    while ((c = getopt(argc, argv, ":ab:c")) != -1)
        printf("option %c (%c) %s\n", c, c == '?' || c == ':' ? optopt : '-', c == 'b' ? optarg : "");
    printf("the rest begins at %d\n", optind);
}

int main(void) {
    numbers("42", 10);
    numbers("  -17abc", 10);
    numbers("+0x1Fg", 0);
    numbers("0x", 16);
    numbers("0x", 0);
    numbers("0755 8", 0);
    numbers("08", 0);
    numbers("zZ", 36);
    numbers("1012", 2);
    numbers("", 10);
    numbers("-", 10);
    numbers("9223372036854775807", 10);
    numbers("9223372036854775808", 10);
    numbers("-9223372036854775808", 10);
    numbers("-9223372036854775809", 10);
    numbers("18446744073709551615", 10);
    numbers("18446744073709551616", 10);
    numbers("99999999999999999999x", 10);
    numbers("-1", 10);

    int a = 0, b = 0, n = -1;
    unsigned int u = 0;
    long l = 0;
    short h = 0;
    char s[20] = "", t[20] = "", c = 0, two[3] = "";
    printf("%d", sscanf("24;80R", "%d;%d", &a, &b));
    printf(" %d %d\n", a, b);
    printf("%d", sscanf("12abc", "%d%n", &a, &n));
    printf(" %d %d\n", a, n);
    n = -1;
    printf("%d", sscanf("abc", "%d%n", &a, &n));
    printf(" %d\n", n);
    printf("%d %d\n", sscanf("", "%d", &a), sscanf("   ", "%d", &a));
    printf("%d", sscanf("word  next one", "%s %s%n", s, t, &n));
    printf(" %s %s %d\n", s, t, n);
    printf("%d", sscanf("12345678", "%3d%*2d%d", &a, &b));
    printf(" %d %d\n", a, b);
    printf("%d", sscanf("ff 0x10 17 010", "%x %i %o %i", &u, &a, &n, &b));
    printf(" %u %d %d %d\n", u, a, n, b);
    printf("%d", sscanf("-5000000000 70000", "%ld %hd", &l, &h));
    printf(" %ld %d\n", l, h);
    printf("%d", sscanf(" x yz", "%c%c%2c", &c, s, two));
    printf(" '%c' '%c' '%c'\n", c, s[0], two[0]);
    printf("%d", sscanf("key = value # rest", "%[a-z] = %[^#]", s, t));
    printf(" '%s' '%s'\n", s, t);
    printf("%d", sscanf("]]a", "%[]]%c", s, &c));
    printf(" '%s' %c\n", s, c);
    printf("%d\n", sscanf("50% off", "%d%% %s", &a, s));
    printf("%d\n", sscanf("1,2,x", "%d,%d,%d", &a, &b, &n));
    printf("%d\n", sscanf("a", "b"));

    printf("turns: %d\n", jumps(2, 3, 5, 7));

    char *one[] = {"p", "-a", "-bval", "-cb", "next", "-x", "file", "-a", NULL};
    options(8, one);
    char *end[] = {"p", "-ca", "--", "-b", NULL};
    options(4, end);
    char *missing[] = {"p", "-b", NULL};
    options(2, missing);
    char *dash[] = {"p", "-", "-a", NULL};
    options(3, dash);
    return 0;
}
