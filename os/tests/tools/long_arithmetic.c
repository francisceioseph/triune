// Long arithmetic.
#include "print.h"

int main(void) {
    long a = 4000000000L, b = -3;
    unsigned long u = 18446744073709551615UL;
    long m = a * a;
    print("%ld %ld %ld %lu %lu\n", a + b, a * b, a / b, u, u + 2);
    print("%ld %ld %ld\n", m, m / 7, m % 1000003);
    print("%lu %ld %ld\n", u / 10, -9223372036854775807L - 1, (long)(int)a);
    print("%ld %ld %lu %ld\n", 1L << 40, -(1L << 40) >> 3, u >> 60, (long)(a < b) + (long)(u > 5) * 10);
    long long x = 123456789012345LL;
    print("%ld %d\n", x % 1000000, (int)(x >> 32));
    return 0;
}
