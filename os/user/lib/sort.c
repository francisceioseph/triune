/* sort.c: sorting, searching, and the numbers of <stdlib.h>. */
#include <inttypes.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>

/* Moves the element k of n down the heap at base until none under it is
   greater. */
static void sink(char *base, size_t k, size_t n, size_t size, int (*order)(const void *, const void *, void *), void *arg) {
    for (;;) {
        size_t child = 2 * k + 1;
        if (child >= n)
            return;
        if (child + 1 < n && order(base + child * size, base + (child + 1) * size, arg) < 0)
            child++;
        char *a = base + k * size, *b = base + child * size;
        if (order(a, b, arg) >= 0)
            return;
        for (size_t i = 0; i < size; i++) {
            char c = a[i];
            a[i] = b[i];
            b[i] = c;
        }
        k = child;
    }
}

/* By a heap: no order of the elements makes it slow, and it needs no memory. */
void qsort_r(void *base, size_t n, size_t size,
             int (*order)(const void *a, const void *b, void *arg), void *arg) {
    char *p = base;
    for (size_t k = n / 2; k > 0; k--)
        sink(p, k - 1, n, size, order, arg);
    for (size_t m = n; m > 1; m--) {
        char *last = p + (m - 1) * size;
        for (size_t i = 0; i < size; i++) {
            char c = p[i];
            p[i] = last[i];
            last[i] = c;
        }
        sink(p, 0, m - 1, size, order, arg);
    }
}

/* The order of qsort takes no third argument, and one more does it no harm (spec
   §11.4): it is in a register that the function does not read. */
void qsort(void *base, size_t n, size_t size, int (*order)(const void *a, const void *b)) {
    qsort_r(base, n, size, (int (*)(const void *, const void *, void *))order, NULL);
}

void *bsearch(const void *key, const void *base, size_t n, size_t size,
              int (*order)(const void *a, const void *b)) {
    size_t low = 0, high = n;
    while (low < high) {
        size_t middle = low + (high - low) / 2;
        const char *p = (const char *)base + middle * size;
        int c = order(key, p);
        if (c == 0)
            return (void *)p;
        if (c < 0)
            high = middle;
        else
            low = middle + 1;
    }
    return NULL;
}

int abs(int n) {
    return n < 0 ? -n : n;
}

long labs(long n) {
    return n < 0 ? -n : n;
}

long long llabs(long long n) {
    return n < 0 ? -n : n;
}

div_t div(int a, int b) {
    div_t d;
    d.quot = a / b;
    d.rem = a % b;
    return d;
}

ldiv_t ldiv(long a, long b) {
    ldiv_t d;
    d.quot = a / b;
    d.rem = a % b;
    return d;
}

long long atoll(const char *s) {
    return strtol(s, NULL, 10);
}

long long strtoll(const char *s, char **end, int base) {
    return strtol(s, end, base);
}

unsigned long long strtoull(const char *s, char **end, int base) {
    return strtoul(s, end, base);
}

/* The generator of Park and Miller: every number from 1 to 2^31 - 2, once. */
static long seed = 1;

int rand(void) {
    seed = seed * 48271 % 2147483647;
    return (int)seed;
}

void srand(unsigned int n) {
    seed = (long)(n % 2147483646) + 1;
}

lldiv_t lldiv(long long a, long long b) {
    lldiv_t d;
    d.quot = a / b;
    d.rem = a % b;
    return d;
}

intmax_t imaxabs(intmax_t n) {
    return n < 0 ? -n : n;
}

imaxdiv_t imaxdiv(intmax_t a, intmax_t b) {
    imaxdiv_t d;
    d.quot = a / b;
    d.rem = a % b;
    return d;
}

intmax_t strtoimax(const char *s, char **end, int base) {
    return strtol(s, end, base);
}

uintmax_t strtoumax(const char *s, char **end, int base) {
    return strtoul(s, end, base);
}

intmax_t wcstoimax(const wchar_t *s, wchar_t **end, int base) {
    return wcstol(s, end, base);
}

uintmax_t wcstoumax(const wchar_t *s, wchar_t **end, int base) {
    return wcstoul(s, end, base);
}
