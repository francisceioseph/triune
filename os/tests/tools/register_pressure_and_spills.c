// Register pressure and spills.
#include "print.h"

static int id(int x) { return x; }
int main(void) {
    int a = id(1), b = id(2), c = id(3), d = id(4), e = id(5), f = id(6), g = id(7),
        h = id(8), i = id(9), j = id(10), k = id(11), l = id(12), m = id(13), n = id(14);
    int s = id(a + b) + id(c + d) + id(e + f) + id(g + h) + id(i + j) + id(k + l) + id(m + n);
    print("%d %d\n", s, a * b + c * d + e * f + g * h + i * j + k * l + m * n);
    return 0;
}
