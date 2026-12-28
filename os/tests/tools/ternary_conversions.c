// Ternary conversions.
#include "print.h"

int main(void) {
    __tryte t = (__tryte)20000;       /* wraps to 9 trits */
    __tword w = (__tword)-5000000000L;
    unsigned u = (unsigned)(__tword)-1;
    __trit s = (__trit)(__tword)5;    /* the low trit of 1TT */
    __tword k = 2;
    print("%d %ld %u %d\n", (int)t, (long)w, u, (int)s);
    print("%t %t %t\n", w / 1000, w % 1000, (__tword)7 << k);
    __tword m = 0t111;
    m *= 0t11;
    print("%t %d %d\n", m, (int)(m > 0), (int)((__tryte)m == m));
    return 0;
}
