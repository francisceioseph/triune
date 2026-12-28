// Ternary types.
#include "print.h"

int main(void) {
    __tword a = 0t1T0, b = 0h1Z;
    __tryte t = 9841;
    __trit k = 1;
    t = t + 1;
    k = k + 1;
    print("%t %t %t %t %t %t\n", a, b, a & b, a | b, a ^ b, ~a);
    print("%t %t %t %d %d\n", a << 2, b >> 1, (__tword)t, (int)t, (int)k);
    print("%t %t %d\n", __builtin_tmul(a, b), __builtin_tcons(a, b), (int)(a * b));
    __tword big = (__tword)4000000000L * 1000;
    print("%d %ld\n", (int)(a < b), (long)big);
    return 0;
}
