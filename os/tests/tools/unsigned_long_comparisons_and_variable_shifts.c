// Unsigned long comparisons and variable shifts.
#include "print.h"

int main(void) {
    unsigned long big = 0x8000000000000000UL, small = 1;
    long neg = -1;
    unsigned x = 0xF0F0F0F0u;
    int k = 28;
    print("%d %d %d %d\n", big > small, (unsigned long)neg > big, neg < (long)small, big == (big | 0));
    print("%u %u %d %d\n", x << 4, x >> k, 1 << k, -64 >> 3);
    return 0;
}
