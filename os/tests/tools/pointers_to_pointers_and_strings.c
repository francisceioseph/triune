// Pointers to pointers and strings.
#include "print.h"

static char *find(char *s, char c) { for (; *s; s++) if (*s == c) return s; return 0; }
static void set(int **pp, int *v) { *pp = v; }
const char *msg = "con" "cat" "enated";
int main(void) {
    char text[] = "balanced ternary";
    char *p = find(text, 't');
    int v = 9, *q = 0;
    set(&q, &v);
    *q += 1;
    const char **m = &msg;
    print("%s|%d|%s|%c|%d\n", p, v, *m, (*m)[3], p == 0);
    return 0;
}
