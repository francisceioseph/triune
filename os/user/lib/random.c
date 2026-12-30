/* random.c: the generators of System V, of 48 bits, and of BSD. None is for secrets. */
#include <errno.h>
#include <stdlib.h>
#include <string.h>

#define LOW 0xffffffffffffUL
#define A 0x5deece66dUL
#define C 0xb

static unsigned long now = 0x1234abcd330eUL, a = A, c = C;

static unsigned long joined(const unsigned short s[3]) {
    return (unsigned long)s[2] << 32 | (unsigned long)s[1] << 16 | s[0];
}

static void apart(unsigned long v, unsigned short s[3]) {
    s[0] = (unsigned short)v;
    s[1] = (unsigned short)(v >> 16);
    s[2] = (unsigned short)(v >> 32);
}

/* The next number of state, or of the generator that all share if it is NULL. */
static unsigned long next(unsigned short *state) {
    unsigned long v = ((state == NULL ? now : joined(state)) * a + c) & LOW;
    if (state == NULL)
        now = v;
    else
        apart(v, state);
    return v;
}

double erand48(unsigned short state[3]) {
    return (double)next(state) / (double)(LOW + 1);
}

double drand48(void) {
    return erand48(NULL);
}

long nrand48(unsigned short state[3]) {
    return (long)(next(state) >> 17);
}

long lrand48(void) {
    return nrand48(NULL);
}

long jrand48(unsigned short state[3]) {
    return (int)(next(state) >> 16);
}

long mrand48(void) {
    return jrand48(NULL);
}

void srand48(long seed) {
    now = ((unsigned long)seed << 16 | 0x330e) & LOW;
    a = A;
    c = C;
}

unsigned short *seed48(unsigned short state[3]) {
    static unsigned short old[3];
    apart(now, old);
    now = joined(state);
    a = A;
    c = C;
    return old;
}

void lcong48(unsigned short p[7]) {
    now = joined(p);
    a = joined(p + 3);
    c = p[6];
}

/* random: a generator of 64 bits (xorshift*, by Marsaglia and Vigna), whose state is
   at the start of what initstate was given. */
static char first[8] = {1};
static char *state = first;

long random(void) {
    unsigned long x;
    memcpy(&x, state, 8);
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    memcpy(state, &x, 8);
    return (long)(x * 2685821657736338717UL >> 33);
}

void srandom(unsigned int seed) {
    unsigned long x = seed * 11400714819323198485UL + 1;
    memcpy(state, &x, 8);
}

char *initstate(unsigned int seed, char *new, size_t n) {
    if (n < 8) {
        errno = EINVAL;
        return NULL;
    }
    char *old = setstate(new);
    srandom(seed);
    return old;
}

char *setstate(char *new) {
    char *old = state;
    state = new;
    return old;
}
