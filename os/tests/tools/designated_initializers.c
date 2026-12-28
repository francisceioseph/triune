// Designated initializers.
#include "print.h"

static int a[] = { [3] = 7, 8, [1] = 2, [3] = 9 };
static struct { int a[3]; struct { char s[4]; int t; } b[2]; } deep =
    { 1, 2, 3, "abc", 5, { "de", 6 } };
struct p { int x, y; };
union u { struct p p; char c[8]; };
struct flex { int n; char d[]; };
int main(void) {
    for (int i = 0; i < (int)(sizeof a / sizeof *a); i++) print("%d ", a[i]);
    print("\n%d %s %d %s %d\n", deep.a[2], deep.b[0].s, deep.b[0].t, deep.b[1].s, deep.b[1].t);
    struct p b[3] = { [1] = { 5, 6 }, { .y = 1 } };
    print("%d %d %d %d\n", b[0].x, b[1].y, b[2].x, b[2].y);
    union u v = { .p = { 1, .y = 2 } };
    print("%d %d %d\n", v.p.x, v.p.y, (int)sizeof(struct flex));
    return 0;
}
