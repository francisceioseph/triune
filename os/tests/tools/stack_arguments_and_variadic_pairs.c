// Stack arguments and variadic pairs.
#include "print.h"

static long f(int a, int b, int c, int d, int e, long x, int g, long y) {
    return a + b + c + d + e + x * 1000 + g + y * 1000000;
}
int main(void) {
    // x straddles a5 and the stack (spec §11.5).
    print("%ld\n", f(1, 2, 3, 4, 5, 6, 7, 8));
    print("%d %d %d %d %ld %d %ld %s\n", 1, 2, 3, 4, 5000000000L, 6, -7L, "end");
    return 0;
}
