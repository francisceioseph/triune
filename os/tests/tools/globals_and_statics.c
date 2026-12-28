// Globals and statics.
#include "print.h"

int counter;
int table[4] = {1, 2, 3};
const char *names[] = {"zero", "one", "two"};
static int next(void) { static int n = 10; return n++; }
int main(void) {
    counter += 5;
    next(); next();
    print("%d %d %d %s %d %d\n", counter, table[2], table[3], names[1], next(), (int)(sizeof names / sizeof names[0]));
    return 0;
}
