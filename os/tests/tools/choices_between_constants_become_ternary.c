// Choices between constants become ternary.
#include "print.h"

static __trit sign(int i) { return i < 0 ? -1 : i > 0 ? 1 : 0; }
static int twice(__tryte t) { return (int)t * 2; }
int main(void) {
    __trit t = 0;
    for (int i = -1; i <= 1; i++) {
        t = i == 0 ? 1 : -1;
        print("%d %d %d\n", (int)sign(i), (int)t, twice(i ? 9841 : -9841));
    }
    return 0;
}
