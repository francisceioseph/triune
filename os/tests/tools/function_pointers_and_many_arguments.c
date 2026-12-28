// Function pointers and many arguments.
#include "print.h"

static int add(int a, int b) { return a + b; }
static int mul(int a, int b) { return a * b; }
static long eight(int a, long b, int c, long d, int e, int f, long g) {
    return a + b + c + d + e + f + g;
}
int main(void) {
    int (*ops[2])(int, int) = {add, mul};
    int r = 0;
    for (int i = 0; i < 2; i++) r = r * 100 + ops[i](6, 7);
    print("%d %ld\n", r, eight(1, 2, 3, 4, 5, 6, 7000000000L));
    return 0;
}
