// Ternary memory.
#include "print.h"

struct T { char c; __tword w; __tryte t[2]; };
__tword gw = 0t1T1T1T1T;
__tryte trytes[3] = {-9841, 0, 9841};
struct T gt = {'z', -100, {3, -3}};
static __tword sum(int n, ...) {
    va_list ap; va_start(ap, n);
    __tword s = 0;
    for (int i = 0; i < n; i++) s += va_arg(ap, __tword);
    va_end(ap);
    return s;
}
int main(void) {
    struct T local = gt;
    local.w += gw;
    __tword arr[4];
    for (int i = 0; i < 4; i++) arr[i] = (__tword)i * 0t1T;
    print("%t %d %d %t %t %d\n", gw, (int)trytes[0], (int)(trytes[2] + trytes[0]), local.w,
          arr[3], (int)local.t[1]);
    print("%t %d %d\n", sum(8, (__tword)1, (__tword)2, (__tword)3, (__tword)4, (__tword)5,
          (__tword)6, (__tword)7, (__tword)8), (int)_Alignof(struct T), (int)sizeof(struct T));
    return 0;
}
