// Strings and chars.
#include "print.h"

static int len(const char *s) { int n = 0; while (s[n]) n++; return n; }
char g[] = "global";
int main(void) {
    char buf[16] = "abc";
    buf[3] = 'd'; buf[4] = 0;
    signed char sc = (signed char)200;
    unsigned char uc = 300;
    print("%s %d %s %d %d %d\n", buf, len(buf), g, (int)sizeof g, sc, uc);
    return 0;
}
