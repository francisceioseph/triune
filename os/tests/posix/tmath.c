/* <tmath.h> (ADR-0104): ternary reals to and from text. The test reads what this
   writes with tisa::real, which has another way to do it. */
#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <tmath.h>

union real {
    __tdouble x;
    __tword w[2];
};

static void words(__tdouble x) {
    union real r;
    r.x = x;
    printf(" %ld %ld", (long)r.w[1], (long)r.w[0]);
}

/* read TEXT: the number, that of a __tfloat, how much was read, errno. */
static void reads(const char *s, const char *name) {
    char *end;
    errno = 0;
    __tdouble x = strtotd(s, &end);
    int error = errno;
    printf("read %s", name);
    words(x);
    words(strtotf(s, NULL));
    printf(" %d %d\n", (int)(end - s), error);
}

/* write: the number, its texts, the __tfloat and its text. */
static void writes(__tdouble x) {
    char s[80];
    printf("write");
    words(x);
    strfromtd(s, sizeof s, 0, x);
    printf(" %s", s);
    strfromtd(s, sizeof s, 40, x);
    printf(" %s", s);
    strtrits(s, sizeof s, x);
    printf(" %s", s);
    __tfloat f = (__tfloat)x;
    words(f);
    strfromtf(s, sizeof s, 0, f);
    printf(" %s\n", s);
}

static unsigned long state = 32;

static unsigned long next(void) {
    state += 0x9e3779b97f4a7c15ul;
    unsigned long z = state;
    z = (z ^ z >> 30) * 0xbf58476d1ce4e5b9ul;
    z = (z ^ z >> 27) * 0x94d049bb133111ebul;
    return z ^ z >> 31;
}

int main(void) {
    static const char *const texts[] = {
        "0", "1", "0.1", "0.5", "2.5", "12345.678", ".25", "3.", "1e30", "6.02214076e23",
        "1.602176634e-19", "00012.500", "1e2346", "1e2348", "1e-2369", "1e-2370", "4e-2370",
        "7e-2370", "1e-2380", "2e-97", "1e-97", "1e87", "1e86", "1e999999999", "1e-999999999",
        /* Half of 3^46 and of 3^22, where the place of the last trit changes, and
           the middle of two numbers after it. */
        "4431469059826250547964.5", "4431469059826250547964.50001", "4431469059826250547964.4999",
        "4431469059826250547965.5", "4431469059826250547966", "4431469059826250547967.5",
        "4431469059826250547963.5", "13294407179478751643893.5", "13294407179478751643896.5",
        "15690529804.5", "15690529804.500000000000000000000001", "15690529805.5", "15690529807",
        "15690529803.5", "15690529807.5", "47071589413.5", "47071589415",
        "0t1.T", "0t1p-3", "0t1T0", "0t.1", "0tT01.10T1p20", "0t1p4919", "0t1p4920", "0t1p-4965",
        "0t1p-4966", "0t0", "0t11111111111111111111111111111111111111111111111111111p-7",
        "0t1TTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTT",
        "0t0.00000000000000000000000000000000000000000000000000000000001T",
    };
    for (int i = 0; i < (int)(sizeof texts / sizeof texts[0]); i++)
        reads(texts[i], texts[i]);

    /* 1/3 and 1/2 with thousands of digits, and one that decides at the end. */
    static char s[4000];
    memset(s, '3', 3000);
    memcpy(s, "0.", 2);
    reads(s, "thirds");
    strcpy(s, "4431469059826250547964.5");
    memset(s + strlen(s), '0', 2300);
    strcpy(s + 2310, "1");
    reads(s, "above");
    memset(s, '0', 3000);
    strcpy(s + 3000, "7e-3");
    reads(s, "zeros");

    /* What is no number, and what follows one. */
    static const char *const others[] = {
        " +7x", "-0t1T", "0tx", "1e", "1e+", "0t1p", "inf", "-Infinity", "NaN", "", ".", "x", "1.2.3",
    };
    for (int i = 0; i < (int)(sizeof others / sizeof others[0]); i++) {
        char *end;
        __tdouble x = strtotd(others[i], &end);
        char text[40];
        strfromtd(text, sizeof text, 0, x);
        printf("'%s' %s '%s'\n", others[i], text, end);
    }

    writes(1);
    writes(-1.0t / 3);
    writes(0.1t);
    writes(1e30t);
    writes(0t1p-4965);
    writes(0t1p4919);
    writes(0t1p-202);
    for (int i = 0; i < 60; i++) {
        __tdouble x = (long)next();
        x = x * 300 + next() % 300;
        int range = i % 30 == 0 ? 9000 : i % 2 ? 90 : 360;
        for (int e = (int)(next() % (unsigned)range) - range / 2 - 45; e != 0; e += e < 0 ? 1 : -1)
            x = e < 0 ? x / 3 : x * 3;
        writes(x);
    }

    char t[64], small[6];
    for (int i = 1; i < 26; i += 6) {
        strfromtd(t, sizeof t, i, 2.0t / 3);
        printf("%s ", t);
    }
    strfromtd(t, sizeof t, 3, 99960);
    printf("%s ", t);
    strfromtd(t, sizeof t, 3, 0.00099996t);
    printf("%s ", t);
    strtrits(t, sizeof t, -0t1.T);
    printf("%s ", t);
    strtrits(t, sizeof t, 0);
    printf("%s ", t);
    strtrits(t, sizeof t, -TINFINITY);
    printf("%s ", t);
    int n = strfromtd(small, sizeof small, 0, 1.0t / 3);
    printf("%s %d %d\n", small, n, strfromtd(NULL, 0, 5, -TNAN));
    strfromtd(t, sizeof t, 0, tsqrt(2));
    printf("%s %d %d\n", t, tsqrt(9) == 3 && tsqrtf(4) == 2, tisnan(tsqrt(-1)));
    printf("%d %d\n", tfma(0.1t, 10, -1) != 0, tfmaf(2, 3, 4) == 10 && !tisnan(1));
    return 0;
}
