// Pointers and arrays.
#include "print.h"

static int sum(const int *a, int n) { int s = 0; for (int i = 0; i < n; i++) s += a[i]; return s; }
static void swap(int *a, int *b) { int t = *a; *a = *b; *b = t; }
int main(void) {
    int a[5] = {5, 4, 3, 2, 1};
    for (int i = 0; i < 5; i++)
        for (int j = 0; j + 1 < 5 - i; j++)
            if (a[j] > a[j + 1]) swap(&a[j], &a[j + 1]);
    for (int i = 0; i < 5; i++) print("%d ", a[i]);
    int *p = a + 4, *q = &a[1];
    print("| %d %d %ld\n", sum(a, 5), *p - *q, (long)(p - q));
    return 0;
}
