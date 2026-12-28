// Sizes and differences are 32 bits.
#include "print.h"

#include <stddef.h>
#include <stdint.h>
int a[100];
int main(void) {
    size_t n = sizeof a;
    ptrdiff_t d = &a[3] - &a[90];
    unsigned u = sizeof(long) - 9;   /* unsigned int arithmetic wraps at 2^32 */
    print("%u %d %d %u %d\n", n, d, (int)sizeof(size_t), u, (int)(SIZE_MAX == 4294967295u));
    return 0;
}
