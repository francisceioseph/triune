/* demo.c: the M2 demo, a freestanding Tri-C program (no libc) for TVM.

   It mixes the binary world of standard C with TRIUNE's ternary types:
   a small printf over the runtime's __write, balanced-ternary numerals,
   Kleene logic on __trit, a 32-bit FNV-1a hash, 64-bit arithmetic and a
   sort through a function pointer.

       cargo run -p tricc -- tricc/examples/demo.c -o demo.tim
       cargo run -p tvm -- demo.tim
*/

#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>
#include <triune.h>

static void put(char c) { __write(1, &c, 1); }

static void puts_(const char *s) {
    while (*s)
        put(*s++);
}

static void put_unsigned(uint64_t v) {
    char digits[20];
    int n = 0;
    do {
        digits[n++] = (char)('0' + v % 10);
        v /= 10;
    } while (v != 0);
    while (n > 0)
        put(digits[--n]);
}

static void put_signed(int64_t v) {
    if (v < 0) {
        put('-');
        put_unsigned(-(uint64_t)v);
    } else {
        put_unsigned((uint64_t)v);
    }
}

/* Writes w in balanced ternary, most significant trit first. */
static void put_ternary(__tword w) {
    char trits[27];
    int n = 0;
    do {
        __tword low = w - (w >> 1 << 1);   /* the lowest trit: -1, 0 or 1 */
        trits[n++] = low == 1 ? '1' : low == 0 ? '0' : 'T';
        w = w >> 1;                         /* drop it: >> rounds to nearest */
    } while (w != 0);
    while (n > 0)
        put(trits[--n]);
}

/* %d int, %u unsigned, %l long, %s string, %c char, %t __tword. */
static void print(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    for (; *fmt != 0; fmt++) {
        if (*fmt != '%') {
            put(*fmt);
            continue;
        }
        switch (*++fmt) {
        case 'd': put_signed(va_arg(ap, int)); break;
        case 'u': put_unsigned(va_arg(ap, unsigned)); break;
        case 'l': put_signed(va_arg(ap, long)); break;
        case 's': puts_(va_arg(ap, const char *)); break;
        case 'c': put((char)va_arg(ap, int)); break;
        case 't': put_ternary(va_arg(ap, __tword)); break;
        default: put(*fmt);
        }
    }
    va_end(ap);
}

static uint32_t fnv1a(const char *s, size_t n) {
    uint32_t h = 2166136261u;
    for (size_t i = 0; i < n; i++) {
        h ^= (unsigned char)s[i];
        h *= 16777619u;
    }
    return h;
}

struct planet {
    const char *name;
    int moons;
};

static int by_moons(const struct planet *a, const struct planet *b) {
    return a->moons - b->moons;
}

static void sort(struct planet *p, int n,
                 int (*cmp)(const struct planet *, const struct planet *)) {
    for (int i = 1; i < n; i++) {
        struct planet key = p[i];
        int j = i - 1;
        while (j >= 0 && cmp(&p[j], &key) > 0) {
            p[j + 1] = p[j];
            j--;
        }
        p[j + 1] = key;
    }
}

static const char *kleene(__trit t) {
    return t == 1 ? "1" : t == 0 ? "0" : "T";
}

int main(void) {
    print("Hello from Tri-C on TRIUNE!\n\n");

    print("Balanced ternary:\n");
    for (int i = -4; i <= 13; i += 3)
        print("  %d = %t\n", i, (__tword)i);
    print("  0h1Z = %t = %l\n", 0h1Z, (long)0h1Z);

    print("\nKleene logic (& is min, | is max, ~ negates):\n");
    __trit values[3] = {-1, 0, 1};
    for (int i = 0; i < 3; i++)
        for (int j = 0; j < 3; j++) {
            __trit a = values[i], b = values[j];
            print("  %s & %s = %s   %s | %s = %s   ~%s = %s\n",
                  kleene(a), kleene(b), kleene(a & b),
                  kleene(a), kleene(b), kleene(a | b),
                  kleene(a), kleene(~a));
        }

    print("\nFNV-1a(\"a\") = %u\n", fnv1a("a", 1));

    long f = 1;
    for (int i = 2; i <= 20; i++)
        f *= i;
    print("20! = %l\n", f);

    struct planet planets[] = {
        {"Jupiter", 95}, {"Earth", 1}, {"Mars", 2}, {"Venus", 0}, {"Neptune", 16},
    };
    int n = (int)(sizeof planets / sizeof planets[0]);
    sort(planets, n, by_moons);
    print("\nPlanets by moons:");
    for (int i = 0; i < n; i++)
        print(" %s(%d)", planets[i].name, planets[i].moons);
    print("\n");
    return 0;
}
