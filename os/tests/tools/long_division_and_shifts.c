// Long division and shifts.
#include "print.h"

int main(void) {
    long a = -1000000000000L, b = 7;
    unsigned long u = 0xFFFFFFFFFFFFFFFFUL;
    int k = 37;
    print("%ld %ld %ld %ld\n", a / b, a % b, a / -b, a % -b);
    print("%lu %lu %lu\n", u / 3, u % 1000, u / 0x100000000UL);
    print("%ld %ld %lu %ld\n", a >> 3, a << 2, u >> k, 1L << k);
    long c = 3;
    switch (c * 1000000000000L) {
    case 3000000000000L: print("big\n"); break;
    default: print("small\n");
    }
    return 0;
}
