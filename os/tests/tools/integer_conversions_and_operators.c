// Integer conversions and operators.
#include "print.h"

enum color { RED, GREEN = 5, BLUE };
typedef unsigned short u16;
int main(void) {
    u16 s = 65535; s += 2;
    char c = 250; c += 10;
    int neg = -17;
    unsigned big = 3000000000u;
    int sh = 3;
    long l = -1;
    print("%d %d %d %d %d\n", s, c, neg >> 2, neg % 5, -neg / 4);
    print("%d %d %d %u\n", big > 5u, neg < (int)big, (neg & 0xFF) | 0x100, big >> sh);
    print("%d %d %d %ld\n", 1 << 31 < 0, (unsigned)neg > 0u, ~neg, (long)(unsigned)l);
    print("%d %d %d %d\n", RED, GREEN, BLUE, (int)sizeof(enum color));
    int x = 5, y = (x++, x * 2);
    int z = x > 3 && y < 20 || 0;
    print("%d %d %d %d %d\n", x, y, z, !x, x ? 7 : 8);
    return 0;
}
