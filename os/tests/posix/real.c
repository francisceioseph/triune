/* Floating point in the C library (ADR-0095): <math.h>, printf, strtod and
   sscanf. The same program on a host writes os/tests/posix/real.out. */
#include <errno.h>
#include <float.h>
#include <math.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* 14 digits hide the last bits, which the functions of two libraries need not
   agree on. */
#define SHOW(e) printf("%s = %.14g\n", #e, (double)(e))

static void functions(void) {
    static const double at[] = { 0.001, 0.5, 1.0, 1.7, 2.5, 10.25, 40.0 };
    for (int i = 0; i < (int)(sizeof at / sizeof at[0]); i++) {
        double x = at[i], y = 1 / (1 + x);
        SHOW(x);
        SHOW(exp(x)); SHOW(exp2(-x)); SHOW(expm1(x));
        SHOW(log(x)); SHOW(log2(x)); SHOW(log10(x)); SHOW(log1p(x));
        SHOW(sin(x)); SHOW(cos(x)); SHOW(tan(-x));
        SHOW(asin(y)); SHOW(acos(-y)); SHOW(atan(x)); SHOW(atan2(-x, -2));
        SHOW(sinh(x)); SHOW(cosh(x)); SHOW(tanh(x));
        SHOW(asinh(x)); SHOW(acosh(1 + x)); SHOW(atanh(y));
        SHOW(sqrt(x)); SHOW(cbrt(-x)); SHOW(pow(x, 1.5)); SHOW(pow(-x, 3)); SHOW(hypot(x, 4));
        SHOW(erf(x)); SHOW(erfc(x)); SHOW(tgamma(x)); SHOW(lgamma(x)); SHOW(tgamma(-x - 0.25));
    }
    SHOW(sin(1e22)); SHOW(cos(1e300)); SHOW(tan(DBL_MAX));
    SHOW(sinf(1)); SHOW(powf(2, 0.5f)); SHOW(sqrtl(2));
    printf("%d %d %d\n", pow(10, 22) == 1e22, exp2(-1074) == DBL_TRUE_MIN, log10(1e15) == 15);
}

static void parts(void) {
    static const double at[] = { -2.5, -1.5, -0.5, -0.0, 0.49999999999999994, 0.5, 2.5, 4503599627370497.5 };
    for (int i = 0; i < (int)(sizeof at / sizeof at[0]); i++) {
        double x = at[i], w, f = modf(x, &w);
        int e, q;
        double m = frexp(x, &e), r = remquo(x * 7, 3, &q);
        printf("%g: %g %g %g %g %g %ld %ld", x, floor(x), ceil(x), trunc(x), round(x), rint(x),
               lround(x), lrint(x));
        printf(" %g+%g %a*2^%d %g*%d %g\n", w, f, m, e, r, q & 7, fmod(x, 0.75));
    }
    printf("%a %a %a\n", nextafter(1, 2), nextafter(0, -1), (double)nextafterf(1, 0));
    printf("%a %a\n", fma(0.1, 10, -1), ldexp(1.5, -1074));
    printf("%d %d %d %d %d\n", fpclassify(0.0) == FP_ZERO, isnormal(1e-310) != 0,
           fpclassify(1e-40f) == FP_SUBNORMAL, isinf(HUGE_VAL) != 0, signbit(-0.0) != 0);
    printf("%g %g %g %g\n", fmax(NAN, 2), fmin(1, NAN), fdim(5, 3), copysign(3, -0.0));
}

static void errors(void) {
#define ERROR(e) (errno = 0, printf("%s = %g, %s\n", #e, (double)fabs(e), \
                  errno == EDOM ? "EDOM" : errno == ERANGE ? "ERANGE" : "-"))
    ERROR(sqrt(-1)); ERROR(log(0)); ERROR(log(-1)); ERROR(exp(1000)); ERROR(exp(-1000));
    ERROR(pow(0, -1)); ERROR(pow(-2, 0.5)); ERROR(acos(2)); ERROR(fmod(1, 0)); ERROR(tgamma(-1));
    ERROR(pow(-0.0, 3)); ERROR(pow(1, NAN)); ERROR(atanh(1)); ERROR(sin(HUGE_VAL)); ERROR(hypot(NAN, HUGE_VAL));
    ERROR(strtod("1e999", NULL)); ERROR(strtod("1e-999", NULL)); ERROR(expf(100));
}

static void writing(void) {
    static const double at[] = { 0, 1, -1.5, 0.1, 1e23, 123456.789, 9.995, 2.5, 5e-324, DBL_MAX, 1e-5, 100000 };
    for (int i = 0; i < (int)(sizeof at / sizeof at[0]); i++) {
        double x = at[i];
        printf("%f|%e|%g|%a|%.0f|%.2f|%.3g|%#.0e|%+.17g|% G\n", x, x, x, x, x, x, x, x, x, x);
        printf("%12.3f|%-12.3e|%012.4g|%+-9.1f|%#g|%.3a|%*.*f|%.60f\n", x, x, x, x, x, x, 10, 1, x, x);
    }
    printf("%f %5F|%-5e|%05g|%+g\n", HUGE_VAL, HUGE_VAL, HUGE_VAL, -HUGE_VAL, HUGE_VAL);
    printf("%g|%6G|%06f\n", fabs(NAN), fabs(NAN), fabs(NAN));
    printf("%Lg %lf %.1f %.0f %.0f %.0f\n", 1.5L, 2.5, 0.25, 0.5, 1.5, 2.5);
    printf("%hhd %hd %hhu %jd %zu %td %+d % d %#x %#o %05d %-5d|\n", 300, 70000, -1, 5L, sizeof(int),
           (ptrdiff_t)-3, 4, 4, 255, 8, -42, 42);
}

static void reading(void) {
    static const char *const text[] = {
        "0.1", " -12.5e2x", "1e23", "9007199254740993", "2.2250738585072011e-308", "4.9e-324", "2.4e-324",
        "0x1.8p3", "0x.1", "0x", "0xg", "1e", "1e+", ".5", ".", "+", "inf", "-Infinity", "nan(1)x", "infin",
        "1.7976931348623158e308", "1.7976931348623159e308", "8.5", "00012", "1.e2",
        "0.500000000000000166533453693773481063544750213623046875",
        "3.518437208883201171875e13", "7.0385307e-26", "16777217",
    };
    for (int i = 0; i < (int)(sizeof text / sizeof text[0]); i++) {
        char *end, *endf;
        double d = strtod(text[i], &end);
        float f = strtof(text[i], &endf);
        printf("%s: %a \"%s\" %a\n", text[i], d, end, (double)f);
    }
    double a = 0, b = 0;
    float c = 0;
    char word[8];
    int n = sscanf("3.25 -1e2kg 7.5", "%lf %2lf%7s %f", &a, &b, word, &c);
    printf("%d %g %g %s %g\n", n, a, b, word, c);
    n = sscanf("12345.678", "%4lf%*f%f", &a, &c);
    printf("%d %g\n", n, a);
    n = sscanf("x", "%lf", &a);
    printf("%d %d\n", n, sscanf("", "%f", &c));
    printf("%g\n", atof("6.02e23"));
    /* What 17 digits say is the number again. */
    unsigned long bits = 88172645463325252ul;
    int wrong = 0;
    for (int i = 0; i < 300; i++) {
        char line[40];
        bits = bits * 6364136223846793005ul + 1442695040888963407ul;
        union { unsigned long u; double d; } v;
        v.u = bits;
        if (!isfinite(v.d))
            continue;
        snprintf(line, sizeof line, "%.17g", v.d);
        wrong += strtod(line, NULL) != v.d;
    }
    printf("%d wrong\n", wrong);
}

int main(void) {
    functions();
    parts();
    errors();
    writing();
    reading();
    return 0;
}
