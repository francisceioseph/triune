// Binary values become words.
#include "print.h"

static __tword less(__tword a, int b) { return a < b; }
static __tword pick(int c, int i, __tword w) { return c ? i : w; }
int main(void) {
    int i = -2147483647 - 1;
    unsigned u = 4294967295u;
    __tword w = i;
    w += u;
    unsigned char c = 200;
    __tword x = c * 2;
    print("%t %d %d %d\n", w, (int)less(3, 4), (int)pick(0, 1, 7), (int)x);
    return 0;
}
