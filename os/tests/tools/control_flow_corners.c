// Control flow corners.
#include "print.h"

static int calls;
static int touch(int v) { calls++; return v; }
int main(void) {
    int n = 0;
    for (int i = 0; i < 10; i++) {
        switch (i % 3) {
        case 0: continue;
        case 1: n += 10; break;
        default: n += 1;
        }
        if (i == 8) break;
    }
    int a = touch(0) && touch(1);
    int b = touch(1) || touch(1);
    int c = touch(0) || (touch(2) && touch(3));
    unsigned char k = 250;
    int laps = 0;
    while (k != 4) { k++; laps++; }
    print("%d %d %d %d %d %d\n", n, a, b, c, calls, laps);
    return 0;
}
