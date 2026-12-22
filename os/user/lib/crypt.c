/* crypt.c: a function of passwords that is slow to guess (ADR-0093): the
   SHA-256 method $5$ of Ulrich Drepper, as in the C libraries of Linux. */
#include <crypt.h>
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

struct sha256 {
    uint32_t h[8];
    unsigned char block[64];
    int used;
    unsigned long total;
};

static const uint32_t K[64] = {
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2
};

static uint32_t turned(uint32_t x, int n) {
    return x >> n | x << (32 - n);
}

static void take_block(struct sha256 *s) {
    uint32_t w[64];
    for (int i = 0; i < 16; i++)
        w[i] = (uint32_t)s->block[4 * i] << 24 | (uint32_t)s->block[4 * i + 1] << 16
               | (uint32_t)s->block[4 * i + 2] << 8 | (uint32_t)s->block[4 * i + 3];
    for (int i = 16; i < 64; i++) {
        uint32_t x = w[i - 15], y = w[i - 2];
        w[i] = w[i - 16] + (turned(x, 7) ^ turned(x, 18) ^ x >> 3) + w[i - 7]
               + (turned(y, 17) ^ turned(y, 19) ^ y >> 10);
    }
    uint32_t a = s->h[0], b = s->h[1], c = s->h[2], d = s->h[3];
    uint32_t e = s->h[4], f = s->h[5], g = s->h[6], h = s->h[7];
    for (int i = 0; i < 64; i++) {
        uint32_t t = h + (turned(e, 6) ^ turned(e, 11) ^ turned(e, 25)) + ((e & f) ^ (~e & g)) + K[i] + w[i];
        uint32_t u = (turned(a, 2) ^ turned(a, 13) ^ turned(a, 22)) + ((a & b) ^ (a & c) ^ (b & c));
        h = g;
        g = f;
        f = e;
        e = d + t;
        d = c;
        c = b;
        b = a;
        a = t + u;
    }
    s->h[0] += a;
    s->h[1] += b;
    s->h[2] += c;
    s->h[3] += d;
    s->h[4] += e;
    s->h[5] += f;
    s->h[6] += g;
    s->h[7] += h;
}

static void begin(struct sha256 *s) {
    static const uint32_t start[8] = {0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                                      0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19};
    for (int i = 0; i < 8; i++)
        s->h[i] = start[i];
    s->used = 0;
    s->total = 0;
}

static void add(struct sha256 *s, const void *from, size_t n) {
    const unsigned char *p = from;
    s->total += n;
    while (n > 0) {
        int k = 64 - s->used;
        if ((size_t)k > n)
            k = (int)n;
        memcpy(s->block + s->used, p, (size_t)k);
        s->used += k;
        p += k;
        n -= (size_t)k;
        if (s->used == 64) {
            take_block(s);
            s->used = 0;
        }
    }
}

static void finish(struct sha256 *s, unsigned char out[32]) {
    unsigned long bits = s->total * 8;
    unsigned char end[72];
    int n = s->used < 56 ? 56 - s->used : 120 - s->used;
    memset(end, 0, sizeof end);
    end[0] = 0x80;
    for (int i = 0; i < 8; i++)
        end[n + i] = (unsigned char)(bits >> (56 - 8 * i));
    add(s, end, (size_t)n + 8);
    for (int i = 0; i < 32; i++)
        out[i] = (unsigned char)(s->h[i / 4] >> (24 - 8 * (i % 4)));
}

/* n octets of the digest d, again and again. */
static void add_again(struct sha256 *s, const unsigned char d[32], size_t n) {
    for (; n > 32; n -= 32)
        add(s, d, 32);
    add(s, d, n);
}

/* Fills out with n octets of the digest of many copies of from. */
static void stretched(unsigned char *out, const void *from, size_t n, int copies) {
    struct sha256 s;
    unsigned char d[32];
    begin(&s);
    for (int i = 0; i < copies; i++)
        add(&s, from, n);
    finish(&s, d);
    for (size_t i = 0; i < n; i++)
        out[i] = d[i % 32];
}

char *crypt(const char *key, const char *setting) {
    static char out[128];
    static const char letters[65] = "./0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    size_t length = strlen(key);
    if (strncmp(setting, "$5$", 3) != 0 || length > 256) {
        errno = EINVAL;
        return NULL;
    }
    const char *salt = setting + 3;
    long rounds = 5000;
    int said = 0;
    if (strncmp(salt, "rounds=", 7) == 0) {
        char *end;
        rounds = strtol(salt + 7, &end, 10);
        if (*end != '$') {
            errno = EINVAL;
            return NULL;
        }
        rounds = rounds < 1000 ? 1000 : rounds > 999999999 ? 999999999 : rounds;
        said = 1;
        salt = end + 1;
    }
    size_t salted = strcspn(salt, "$");
    if (salted > 16)
        salted = 16;

    struct sha256 s;
    unsigned char a[32], b[32], p[256], q[16];
    begin(&s);
    add(&s, key, length);
    add(&s, salt, salted);
    add(&s, key, length);
    finish(&s, b);
    begin(&s);
    add(&s, key, length);
    add(&s, salt, salted);
    add_again(&s, b, length);
    for (size_t n = length; n > 0; n /= 2) {
        if (n % 2 == 1)
            add(&s, b, 32);
        else
            add(&s, key, length);
    }
    finish(&s, a);
    stretched(p, key, length, (int)length);
    stretched(q, salt, salted, 16 + a[0]);
    for (long i = 0; i < rounds; i++) {
        begin(&s);
        if (i % 2 == 1)
            add(&s, p, length);
        else
            add(&s, a, 32);
        if (i % 3 != 0)
            add(&s, q, salted);
        if (i % 7 != 0)
            add(&s, p, length);
        if (i % 2 == 1)
            add(&s, a, 32);
        else
            add(&s, p, length);
        finish(&s, a);
    }

    char *to = out;
    to += sprintf(to, said ? "$5$rounds=%ld$" : "$5$", rounds);
    memcpy(to, salt, salted);
    to += salted;
    *to++ = '$';
    /* Three octets at a time, in an order of their own, in four letters. */
    int x = 0, y = 10, z = 20;
    for (int i = 0; i < 11; i++) {
        uint32_t v = i < 10 ? (uint32_t)a[x] << 16 | (uint32_t)a[y] << 8 | (uint32_t)a[z]
                            : (uint32_t)a[31] << 8 | (uint32_t)a[30];
        for (int k = 0; k < (i < 10 ? 4 : 3); k++) {
            *to++ = letters[v & 63];
            v >>= 6;
        }
        int last = z;
        z = y + 1;
        y = x + 1;
        x = last + 1;
    }
    *to = 0;
    memset(p, 0, sizeof p);
    return out;
}

/* 0 if password is the one that hash was made of; an empty hash is that of the
   empty password. It takes as long for a hash that nothing gives, such as "*". */
int crypt_checkpass(const char *password, const char *hash) {
    if (hash[0] == 0 && password[0] == 0)
        return 0;
    const char *made = crypt(password, hash);
    if (made == NULL) {
        crypt(password, "$5$rounds=1000$nobody$");
        errno = EACCES;
        return -1;
    }
    /* Every letter is looked at, so that the time does not tell which is the
       first that differs. */
    size_t n = strlen(made);
    int differ = strlen(hash) != n;
    for (size_t i = 0; i < n && hash[i] != 0; i++)
        differ |= made[i] != hash[i];
    if (differ)
        errno = EACCES;
    return differ ? -1 : 0;
}
