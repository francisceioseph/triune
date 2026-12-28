// Switch and goto.
#include "print.h"

static const char *name(int n) {
    switch (n) {
    case 1: return "one";
    case 2: case 3: return "two or three";
    case -5: return "minus five";
    case 100: return "hundred";
    default: return "other";
    }
}
int main(void) {
    int fall = 0;
    switch (2) { case 1: fall += 1; case 2: fall += 2; case 3: fall += 3; break; case 4: fall += 4; }
    int i = 0;
again:
    if (++i < 5) goto again;
    print("%s,%s,%s,%s,%s,%s %d %d\n", name(1), name(3), name(-5), name(100), name(7), name(0), fall, i);
    return 0;
}
