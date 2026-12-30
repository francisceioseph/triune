/* regex.c: regular expressions (ADR-0092).

   regcomp reads the pattern into a tree, and writes the tree as a program of
   a few kinds of instruction. regexec follows every way through the program at
   once, character by character of UTF-8, as Thompson's grep did, so that the time is at most in
   proportion to the pattern times the string. Where two ways meet at an
   instruction, the better one goes on: the one that began first; then the one
   whose parts, from left to right, reach further, for which the program has
   tags between them; then the one that came first. So the match is the leftmost
   and longest that POSIX asks for, and so are its parts. Only the turns of a
   repetition are not compared: (a|ab|b)* may split "ab" in one turn or in two.

   Only \1 to \9 cannot be followed so, since what they match depends on the way.
   A program with them tries one way after another, which can take long. */
#include <ctype.h>
#include <limits.h>
#include <regex.h>
#include <stdlib.h>
#include <string.h>
#include <utf8.h>
#include <wctype.h>

/* ---- The tree ---- */

enum { NONE, CHARACTER, ANY, SET, BEGIN, END, GROUP, BACK, REPEAT, JOIN, EITHER };

struct node {
    int kind;
    int a, b;                     /* the character, set or group; or how often */
    struct node *left, *right;
};

/* A set of characters: those of ASCII as bits, and the others as ranges of the
   program, from ranges[from] to before ranges[to], and as classes of
   <wctype.h>, one bit for each. */
struct set {
    unsigned int bits[4];
    int from, to;
    int classes;
    char negate, icase;           /* of what is not ASCII */
};

struct range {
    int low, high;
};

/* ---- The program ---- */

enum { I_CHARACTER, I_ANY, I_SET, I_BEGIN, I_END, I_BACK, I_SLOT, I_SPLIT, I_JUMP, I_ENTER, I_AGAIN, I_LEAVE, I_MATCH };

struct step {
    int op;
    int x, y;                     /* where to go; for I_SPLIT, better x than y */
};

/* No pattern needs more, and the ways are followed by recursion. */
#define MOST_STEPS 6000

struct program {
    struct step *steps;
    int n, room;
    struct set *sets;
    int nsets;
    struct range *ranges;
    int nranges;
    int groups;                   /* with the whole match, which is group 0 */
    int tags;
    int loops;
    int back;                     /* whether there is a \1 */
    int flags;
    int begins;                   /* whether every match is at the start */
    unsigned int first[8];        /* the octets that may begin a match */
    int empty;                    /* or whether there is an empty one */
    char *plain;                  /* the text, if the program has nothing else */
};

/* The state of regcomp. */
struct reader {
    const char *p;
    int flags;
    int error;
    int depth;
    int open;                     /* groups that are open, as bits, up to 9 */
    int closed;                   /* and closed */
    struct program *g;
    struct node **all;            /* the nodes, to free them */
    int count, room;
};

static struct node *node(struct reader *r, int kind, int a, int b, struct node *left, struct node *right) {
    if (r->count > MOST_STEPS) {
        r->error = REG_ESPACE;
        return NULL;
    }
    if (r->count == r->room) {
        int room = r->room == 0 ? 32 : r->room * 2;
        struct node **all = realloc(r->all, room * sizeof(struct node *));
        if (all == NULL) {
            r->error = REG_ESPACE;
            return NULL;
        }
        r->all = all;
        r->room = room;
    }
    struct node *t = malloc(sizeof(struct node));
    if (t == NULL) {
        r->error = REG_ESPACE;
        return NULL;
    }
    t->kind = kind;
    t->a = a;
    t->b = b;
    t->left = left;
    t->right = right;
    r->all[r->count++] = t;
    return t;
}

static void put(unsigned int *bits, int c) {
    bits[c / 32] |= 1u << (c % 32);
}

static int has(const unsigned int *bits, int c) {
    return (int)((bits[c / 32] >> (c % 32)) & 1);
}

/* The character at s, of a string with a 0 at its end; returns its length. */
static int next(const char *s, int *c) {
    *c = (unsigned char)*s;
    return *c < 0x80 ? 1 : utf8_get(s, 4, c);
}

/* Whether c, which is not ASCII, is in the ranges and classes of s. */
static int listed(const struct program *g, const struct set *s, int c) {
    for (int i = s->from; i < s->to; i++) {
        if (c >= g->ranges[i].low && c <= g->ranges[i].high)
            return 1;
    }
    for (int k = 1; k <= 12 && s->classes != 0; k++) {
        if ((s->classes >> k & 1) && iswctype(c, k))
            return 1;
    }
    return 0;
}

static int in_set(const struct program *g, const struct set *s, int c) {
    if (c < 128)
        return has(s->bits, c);
    int in = listed(g, s, c);
    if (!in && s->icase) {
        /* Some have a form in ASCII, as the sign of the kelvin has. */
        int low = towlower(c), up = towupper(c);
        in = listed(g, s, low) || listed(g, s, up);
        if (low < 128 || up < 128)
            return in ? !s->negate : has(s->bits, low < 128 ? low : up);
    }
    return in != s->negate;
}

/* Adds the characters from low to high to s, the last set of the program. */
static int add_range(struct reader *r, struct set *s, int low, int high) {
    struct program *g = r->g;
    for (int c = low; c <= high && c < 128; c++)
        put(s->bits, c);
    if (high < 128)
        return 1;
    struct range *ranges = realloc(g->ranges, (g->nranges + 1) * sizeof(struct range));
    if (ranges == NULL) {
        r->error = REG_ESPACE;
        return 0;
    }
    g->ranges = ranges;
    ranges[g->nranges].low = low;
    ranges[g->nranges].high = high;
    g->nranges++;
    s->to = g->nranges;
    return 1;
}

/* A new set of the program, empty; its number, or -1. */
static int new_set(struct reader *r) {
    struct set *sets = realloc(r->g->sets, (r->g->nsets + 1) * sizeof(struct set));
    if (sets == NULL) {
        r->error = REG_ESPACE;
        return -1;
    }
    r->g->sets = sets;
    memset(&sets[r->g->nsets], 0, sizeof(struct set));
    sets[r->g->nsets].from = sets[r->g->nsets].to = r->g->nranges;
    return r->g->nsets++;
}

/* ---- Reading the pattern ---- */

/* The class of <wctype.h> whose name is the n octets at name, or 0. */
static int class_of(const char *name, int n) {
    char text[8];
    if (n >= (int)sizeof text)
        return 0;
    memcpy(text, name, (size_t)n);
    text[n] = 0;
    return wctype(text);
}

/* What ends [. or [= or [: after p, or NULL. */
static const char *closing(const char *p, int c) {
    while (*p != 0 && (*p != c || p[1] != ']'))
        p++;
    return *p == 0 ? NULL : p;
}

/* One end of a range, or a single character; -1 if it is wrong. */
static int member(struct reader *r) {
    if (*r->p == '[' && (r->p[1] == '.' || r->p[1] == '=')) {
        const char *end = closing(r->p + 2, r->p[1]);
        if (end == NULL) {
            r->error = REG_EBRACK;
            return -1;
        }
        int c;
        if (end == r->p + 2 || end != r->p + 2 + next(r->p + 2, &c)) {
            r->error = REG_ECOLLATE;
            return -1;
        }
        r->p = end + 2;
        return c;
    }
    int c;
    r->p += next(r->p, &c);
    return c;
}

/* The [...] whose '[' has been read. */
static struct node *brackets(struct reader *r) {
    int k = new_set(r);
    if (k < 0)
        return NULL;
    struct set *s = &r->g->sets[k];
    int negate = *r->p == '^';
    r->p += negate;
    const char *start = r->p;
    while (*r->p != ']' || r->p == start) {
        if (*r->p == 0) {
            r->error = REG_EBRACK;
            return NULL;
        }
        if (*r->p == '[' && r->p[1] == ':') {
            const char *end = closing(r->p + 2, ':');
            if (end == NULL) {
                r->error = REG_EBRACK;
                return NULL;
            }
            int class = class_of(r->p + 2, (int)(end - r->p) - 2);
            if (class == 0) {
                r->error = REG_ECTYPE;
                return NULL;
            }
            for (int c = 1; c < 128; c++) {
                if (iswctype(c, class))
                    put(s->bits, c);
            }
            s->classes |= 1 << class;
            r->p = end + 2;
            continue;
        }
        int low = member(r);
        int high = low;
        if (low >= 0 && *r->p == '-' && r->p[1] != ']' && r->p[1] != 0) {
            r->p++;
            high = member(r);
        }
        if (r->error != 0)
            return NULL;
        if (high < low) {
            r->error = REG_ERANGE;
            return NULL;
        }
        if (!add_range(r, s, low, high))
            return NULL;
    }
    r->p++;
    if (r->flags & REG_ICASE) {
        s->icase = 1;
        for (int c = 'a'; c <= 'z'; c++) {
            if (has(s->bits, c) || has(s->bits, toupper(c))) {
                put(s->bits, c);
                put(s->bits, toupper(c));
            }
        }
    }
    if (negate) {
        s->negate = 1;
        for (int i = 0; i < 4; i++)
            s->bits[i] = ~s->bits[i];
        if (r->flags & REG_NEWLINE)
            s->bits[0] &= ~(1u << '\n');
    }
    s->bits[0] &= ~1u;
    return node(r, SET, k, 0, NULL, NULL);
}

static struct node *either(struct reader *r);

static int extended(const struct reader *r) {
    return r->flags & REG_EXTENDED;
}

/* Whether what is next ends a branch. */
static int at_end(const struct reader *r) {
    const char *p = r->p;
    if (*p == 0)
        return 1;
    if (extended(r))
        return *p == '|' || (*p == ')' && r->depth > 0);
    return *p == '\\' && (p[1] == '|' || (p[1] == ')' && r->depth > 0));
}

static struct node *group(struct reader *r) {
    int k = r->g->groups++;
    r->depth++;
    if (r->depth > 200) {
        r->error = REG_ESPACE;
        return NULL;
    }
    struct node *t = either(r);
    if (r->error != 0)
        return NULL;
    if (*r->p == 0) {
        r->error = REG_EPAREN;
        return NULL;
    }
    r->p += extended(r) ? 1 : 2;
    r->depth--;
    if (k < 10)
        r->closed |= 1 << k;
    return node(r, GROUP, k, 0, t, NULL);
}

static struct node *literal(struct reader *r, int c) {
    if ((r->flags & REG_ICASE) && (iswalpha(c) || towlower(c) != towupper(c))) {
        int k = new_set(r);
        if (k < 0)
            return NULL;
        struct set *s = &r->g->sets[k];
        s->icase = 1;
        if (!add_range(r, s, towlower(c), towlower(c)) || !add_range(r, s, towupper(c), towupper(c)))
            return NULL;
        return node(r, SET, k, 0, NULL, NULL);
    }
    return node(r, CHARACTER, c, 0, NULL, NULL);
}

/* One character, class, group or anchor; first says whether it begins a
   branch. */
static struct node *atom(struct reader *r, int first) {
    int c, d;
    r->p += next(r->p, &c);
    int length = next(r->p, &d);
    switch (c) {
    case '.':
        return node(r, ANY, 0, 0, NULL, NULL);
    case '[':
        return brackets(r);
    case '^':
        if (extended(r) || first)
            return node(r, BEGIN, 0, 0, NULL, NULL);
        break;
    case '$':
        if (extended(r) || at_end(r))
            return node(r, END, 0, 0, NULL, NULL);
        break;
    case '(':
        if (extended(r))
            return group(r);
        break;
    case '*':
    case '+':
    case '?':
    case '{':
        if (extended(r)) {
            r->error = REG_BADRPT;
            return NULL;
        }
        break;
    case '\\':
        if (d == 0) {
            r->error = REG_EESCAPE;
            return NULL;
        }
        r->p += length;
        if (!extended(r) && d == '(')
            return group(r);
        if (!extended(r) && d == ')') {
            r->error = REG_EPAREN;
            return NULL;
        }
        if (!extended(r) && d == '{') {
            r->error = REG_BADRPT;
            return NULL;
        }
        if (d >= '1' && d <= '9') {
            if ((r->closed >> (d - '0') & 1) == 0) {
                r->error = REG_ESUBREG;
                return NULL;
            }
            r->g->back = 1;
            return node(r, BACK, d - '0', 0, NULL, NULL);
        }
        return literal(r, d);
    }
    return literal(r, c);
}

/* A number of { }, or -1 if there is none. */
static int number(struct reader *r) {
    if (!isdigit(*r->p))
        return -1;
    int n = 0;
    while (isdigit(*r->p)) {
        if (n <= 255)
            n = n * 10 + *r->p - '0';
        r->p++;
    }
    return n;
}

/* Reads a repetition into *least and *most, -1 for no limit; 0 if none is
   next. */
static int repeats(struct reader *r, int *least, int *most) {
    const char *p = r->p;
    int c = *p;
    if (!extended(r)) {
        if (c == '\\' && (p[1] == '{' || p[1] == '+' || p[1] == '?')) {
            c = p[1];
            p++;
        } else if (c != '*')
            return 0;
    }
    if (c != '*' && c != '+' && c != '?' && c != '{')
        return 0;
    r->p = p + 1;
    *least = c == '+';
    *most = c == '?' ? 1 : -1;
    if (c != '{')
        return 1;
    *least = *r->p == ',' ? 0 : number(r);
    *most = *least;
    if (*r->p == ',') {
        r->p++;
        *most = number(r);
    }
    if (*r->p == 0) {
        r->error = REG_EBRACE;
        return 0;
    }
    if (!extended(r)) {
        if (*r->p != '\\') {
            r->error = REG_BADBR;
            return 0;
        }
        r->p++;
    }
    if (*r->p != '}' || *least < 0 || *least > RE_DUP_MAX || *most > RE_DUP_MAX
        || (*most >= 0 && *most < *least)) {
        r->error = REG_BADBR;
        return 0;
    }
    r->p++;
    return 1;
}

static struct node *branch(struct reader *r) {
    struct node *all = NULL;
    int first = 1, begun = 0;     /* begun: only a ^ came */
    while (!at_end(r) && r->error == 0) {
        struct node *t = NULL;
        /* A * that begins an expression is a character in a basic one. */
        if (!extended(r) && (first || begun) && *r->p == '*') {
            r->p++;
            t = literal(r, '*');
        } else
            t = atom(r, first);
        if (r->error != 0)
            return NULL;
        int anchor = t->kind == BEGIN;
        begun = anchor;
        first = 0;
        int least, most;
        while (!(anchor && !extended(r)) && repeats(r, &least, &most))
            t = node(r, REPEAT, least, most, t, NULL);
        if (r->error != 0 || t == NULL)
            return NULL;
        all = all == NULL ? t : node(r, JOIN, 0, 0, all, t);
    }
    return all == NULL ? node(r, NONE, 0, 0, NULL, NULL) : all;
}

static struct node *either(struct reader *r) {
    struct node *t = branch(r);
    while (r->error == 0 && *r->p == (extended(r) ? '|' : '\\') && (extended(r) || r->p[1] == '|')) {
        r->p += extended(r) ? 1 : 2;
        struct node *other = branch(r);
        t = node(r, EITHER, 0, 0, t, other);
    }
    return t;
}

/* ---- Writing the program ---- */

/* Adds a step; returns where it is. */
static int emit(struct reader *r, int op, int x, int y) {
    struct program *g = r->g;
    if (g->n == g->room) {
        int room = g->room == 0 ? 32 : g->room * 2;
        struct step *steps = room > 2 * MOST_STEPS ? NULL : realloc(g->steps, room * sizeof(struct step));
        if (steps == NULL) {
            r->error = REG_ESPACE;
            return 0;
        }
        g->steps = steps;
        g->room = room;
    }
    g->steps[g->n].op = op;
    g->steps[g->n].x = x;
    g->steps[g->n].y = y;
    return g->n++;
}

/* Whether everything that t matches is of one length, in characters. */
static int fixed(const struct node *t, long *length) {
    long a, b;
    *length = 0;
    switch (t->kind) {
    case CHARACTER:
    case ANY:
    case SET:
        *length = 1;
        return 1;
    case GROUP:
        return fixed(t->left, length);
    case BACK:
        return 0;
    case REPEAT:
        if (!fixed(t->left, &a) || (t->a != t->b && a != 0))
            return 0;
        *length = a * t->a;
        return 1;
    case JOIN:
        if (!fixed(t->left, &a) || !fixed(t->right, &b))
            return 0;
        *length = a + b;
        return 1;
    case EITHER:
        if (!fixed(t->left, &a) || !fixed(t->right, &b) || a != b)
            return 0;
        *length = a;
        return 1;
    }
    return 1;
}

static void write_node(struct reader *r, const struct node *t);

/* Parts that follow each other. The tag after one has a lower number than those
   inside it: first the part reaches as far as it can, then its own parts. */
static void write_join(struct reader *r, const struct node *t) {
    const struct node *part = t->kind == JOIN ? t->right : t;
    if (t->kind == JOIN)
        write_join(r, t->left);
    long length;
    int tag = fixed(part, &length) ? 0 : ++r->g->tags;
    write_node(r, part);
    if (tag != 0)
        emit(r, I_SLOT, tag, 0);
}

static void write_repeat(struct reader *r, const struct node *t) {
    struct program *g = r->g;
    for (int i = 0; i < t->a && r->error == 0; i++) {
        /* The last that must be there is the one that goes round. */
        if (i + 1 == t->a && t->b < 0)
            break;
        write_node(r, t->left);
    }
    if (t->b < 0) {
        /* A turn after the first MUST take something, so that a group in it
           keeps what the last such turn gave it. */
        int skip = t->a == 0 ? emit(r, I_SPLIT, g->n + 1, 0) : -1;
        int loop = g->loops++;
        emit(r, I_ENTER, loop, 0);
        int start = g->n;
        write_node(r, t->left);
        emit(r, I_LEAVE, loop, 0);
        emit(r, I_SPLIT, g->n + 1, g->n + 3);
        emit(r, I_AGAIN, loop, 0);
        emit(r, I_JUMP, start, 0);
        if (skip >= 0 && r->error == 0)
            g->steps[skip].y = g->n;
        return;
    }
    /* Each of the rest is inside the one before. */
    int from = g->n;
    for (int i = t->a; i < t->b && r->error == 0; i++) {
        emit(r, I_SPLIT, g->n + 1, -1);
        write_node(r, t->left);
    }
    for (int i = from; i < g->n && r->error == 0; i++) {
        if (g->steps[i].op == I_SPLIT && g->steps[i].y == -1)
            g->steps[i].y = g->n;
    }
}

static void write_node(struct reader *r, const struct node *t) {
    struct program *g = r->g;
    if (r->error != 0)
        return;
    if (g->n > MOST_STEPS) {
        r->error = REG_ESPACE;
        return;
    }
    switch (t->kind) {
    case CHARACTER: emit(r, I_CHARACTER, t->a, 0); break;
    case ANY: emit(r, I_ANY, 0, 0); break;
    case SET: emit(r, I_SET, t->a, 0); break;
    case BEGIN: emit(r, I_BEGIN, 0, 0); break;
    case END: emit(r, I_END, 0, 0); break;
    case BACK: emit(r, I_BACK, t->a, 0); break;
    case JOIN: write_join(r, t); break;
    case REPEAT: write_repeat(r, t); break;
    case GROUP:
        emit(r, I_SLOT, -2 * t->a, 0);
        write_node(r, t->left);
        emit(r, I_SLOT, -2 * t->a - 1, 0);
        break;
    case EITHER: {
        int split = emit(r, I_SPLIT, g->n + 1, 0);
        write_node(r, t->left);
        int jump = emit(r, I_JUMP, 0, 0);
        if (r->error != 0)
            return;
        g->steps[split].y = g->n;
        write_node(r, t->right);
        if (r->error == 0)
            g->steps[jump].x = g->n;
        break;
    }
    }
}

/* ---- What can begin a match ---- */

static void beginnings(struct program *g, int at, char *seen) {
    while (!seen[at]) {
        seen[at] = 1;
        const struct step *s = &g->steps[at];
        switch (s->op) {
        case I_CHARACTER: {
            char text[4];
            utf8_put(text, s->x);
            put(g->first, (unsigned char)text[0]);
            return;
        }
        case I_ANY:
            memset(g->first, 255, sizeof g->first);
            return;
        case I_SET: {
            const struct set *set = &g->sets[s->x];
            for (int i = 0; i < 4; i++)
                g->first[i] |= set->bits[i];
            if (set->negate || set->icase || set->classes != 0 || set->from < set->to)
                memset(g->first + 4, 255, 4 * sizeof g->first[0]);
            return;
        }
        case I_MATCH:
        case I_END:
        case I_BACK:
            g->empty = 1;
            return;
        case I_JUMP:
            at = s->x;
            break;
        case I_SPLIT:
            beginnings(g, s->x, seen);
            at = s->y;
            break;
        default:
            at++;
        }
    }
}

int regcomp(regex_t *re, const char *pattern, int flags) {
    struct reader r;
    memset(&r, 0, sizeof r);
    re->re_nsub = 0;
    re->__program = NULL;
    struct program *g = calloc(1, sizeof(struct program));
    if (g == NULL)
        return REG_ESPACE;
    r.p = pattern;
    r.flags = flags;
    r.g = g;
    g->flags = flags;
    g->groups = 1;
    struct node *t = either(&r);
    if (r.error == 0 && *r.p != 0)
        r.error = REG_EPAREN;
    if (r.error == 0) {
        write_node(&r, t);
        emit(&r, I_MATCH, 0, 0);
    }
    for (int i = 0; i < r.count; i++)
        free(r.all[i]);
    free(r.all);
    if (r.error == 0) {
        /* The slots are the start, the tags, and then two for each group. */
        for (int i = 0; i < g->n; i++) {
            if (g->steps[i].op == I_SLOT && g->steps[i].x < 0)
                g->steps[i].x = g->tags + 1 - g->steps[i].x;
        }
        char *seen = calloc(1, g->n);
        if (seen == NULL)
            r.error = REG_ESPACE;
        else
            beginnings(g, 0, seen);
        free(seen);
        g->begins = g->steps[0].op == I_BEGIN && !(flags & REG_NEWLINE);
        /* An octet that is of no character could be found inside one. */
        int n = 0;
        while (g->steps[n].op == I_CHARACTER && (g->steps[n].x & ~0x7f) != 0xdc80)
            n++;
        if (n > 0 && g->steps[n].op == I_MATCH) {
            /* Without memory for it, the program does. */
            g->plain = malloc(4 * n + 1);
            int size = 0;
            for (int i = 0; i < n && g->plain != NULL; i++)
                size += utf8_put(g->plain + size, g->steps[i].x);
            if (g->plain != NULL)
                g->plain[size] = 0;
        }
    }
    re->__program = g;
    if (r.error != 0) {
        regfree(re);
        return r.error;
    }
    re->re_nsub = (size_t)(g->groups - 1);
    return 0;
}

void regfree(regex_t *re) {
    struct program *g = re->__program;
    if (g == NULL)
        return;
    free(g->steps);
    free(g->sets);
    free(g->ranges);
    free(g->plain);
    free(g);
    re->__program = NULL;
}

/* ---- Following every way at once ---- */

struct run {
    const struct program *g;
    const char *text;
    int flags;
    int slots;                    /* 1 if only a yes or no is asked */
    int size;                     /* and where each loop began its turn */
    /* For each step, where it was seen last, and its slots now. */
    long *seen;
    long *kept;
    /* The steps that wait for a character. */
    int *list;
    int n;
    long *now;                    /* the slots of the way being followed */
    long *best;
    int found;
};

/* Copies the slots of a way: with only a yes or no asked, there is one. */
static void copy(const struct run *r, long *to, const long *from) {
    if (r->size == 1)
        *to = *from;
    else
        memcpy(to, from, r->size * sizeof(long));
}

/* Whether a goes on, and not b: 1, 0, or -1 for b. */
static int better(const struct run *r, const long *a, const long *b) {
    if (a[0] != b[0])
        return a[0] < b[0] ? 1 : -1;
    int tags = r->slots > 1 ? r->g->tags : 0;
    for (int i = 1; i <= tags; i++) {
        if (a[i] != b[i])
            return a[i] > b[i] ? 1 : -1;
    }
    return 0;
}

static int at_begin(const struct program *g, const char *text, long i, int flags) {
    if (i == 0)
        return !(flags & REG_NOTBOL);
    return (g->flags & REG_NEWLINE) && text[i - 1] == '\n';
}

static int at_finish(const struct program *g, const char *text, long i, int flags) {
    if (text[i] == 0)
        return !(flags & REG_NOTEOL);
    return (g->flags & REG_NEWLINE) && text[i] == '\n';
}

/* Follows the way in r->now from step at, before the octet i. */
static void follow(struct run *r, int at, long i) {
    for (;;) {
        long *kept = r->kept + (long)at * r->size;
        if (r->seen[at] == i) {
            if (better(r, r->now, kept) <= 0)
                return;
        } else if (r->g->steps[at].op <= I_SET)
            r->list[r->n++] = at;
        r->seen[at] = i;
        copy(r, kept, r->now);
        const struct step *s = &r->g->steps[at];
        switch (s->op) {
        case I_BEGIN:
            if (!at_begin(r->g, r->text, i, r->flags))
                return;
            at++;
            break;
        case I_END:
            if (!at_finish(r->g, r->text, i, r->flags))
                return;
            at++;
            break;
        case I_JUMP:
            at = s->x;
            break;
        case I_SPLIT:
            follow(r, s->x, i);
            at = s->y;
            break;
        case I_SLOT:
        case I_ENTER:
        case I_AGAIN: {
            at++;
            if (r->slots == 1)
                break;
            int slot = s->op == I_SLOT ? s->x : r->slots + s->x;
            long old = r->now[slot];
            r->now[slot] = s->op == I_ENTER ? -1 : i;
            follow(r, at, i);
            r->now[slot] = old;
            return;
        }
        case I_LEAVE:
            if (r->slots > 1 && r->now[r->slots + s->x] == i)
                return;
            at++;
            break;
        case I_MATCH:
            /* The one found before is shorter, unless it began earlier. */
            if (!r->found || r->now[0] < r->best[0]
                || (r->now[0] == r->best[0] && (i > r->best[r->slots] || better(r, r->now, r->best) > 0))) {
                memcpy(r->best, r->now, r->slots * sizeof(long));
                r->best[r->slots] = i;
                r->found = 1;
            }
            return;
        default:
            return;
        }
    }
}

static int follow_all(struct run *r, const char *text) {
    const struct program *g = r->g;
    int *old = r->list + g->n;
    long *kept = r->kept + (long)g->n * r->size;
    r->n = 0;
    for (int k = 0; k < g->n; k++)
        r->seen[k] = -1;
    int length;
    for (long i = 0;; i += length) {
        int c;
        length = next(text + i, &c);
        if (!r->found && (g->empty || has(g->first, (unsigned char)text[i])) && !(g->begins && i > 0)) {
            for (int k = 1; k < r->size; k++)
                r->now[k] = -1;
            r->now[0] = i;
            follow(r, 0, i);
        }
        if (r->found && r->slots == 1)
            return 1;
        if (c == 0 || (r->n == 0 && (r->found || g->begins)))
            return r->found;
        /* What waits takes the character, and becomes what is followed next. */
        int n = r->n;
        memcpy(old, r->list, n * sizeof(int));
        r->n = 0;
        for (int k = 0; k < n; k++)
            copy(r, kept + (long)k * r->size, r->kept + (long)old[k] * r->size);
        for (int k = 0; k < n; k++) {
            const struct step *s = &g->steps[old[k]];
            int takes = s->op == I_CHARACTER ? c == s->x
                      : s->op == I_SET ? in_set(g, &g->sets[s->x], c)
                      : c != '\n' || !(g->flags & REG_NEWLINE);
            const long *slots = kept + (long)k * r->size;
            if (!takes || (r->found && slots[0] > r->best[0]))
                continue;
            copy(r, r->now, slots);
            follow(r, old[k] + 1, i + length);
        }
    }
}

/* ---- One way after another, for \1 ---- */

/* What to do when a way ends: go on from step at with octet i, or, if at is
   negative, bring slot -at - 1 back to i. */
struct turn {
    int at;
    long i;
};

struct stack {
    struct turn *turns;
    long n, room;
};

static int push(struct stack *s, int at, long i) {
    if (s->n == s->room) {
        long room = s->room == 0 ? 64 : s->room * 2;
        struct turn *turns = realloc(s->turns, room * sizeof(struct turn));
        if (turns == NULL)
            return 0;
        s->turns = turns;
        s->room = room;
    }
    s->turns[s->n].at = at;
    s->turns[s->n].i = i;
    s->n++;
    return 1;
}

/* How many octets of b are the same characters as the n octets at a, or -1.
   Without regard to case, they may be more or fewer. */
static long same(const struct program *g, const char *a, const char *b, long n) {
    long at = 0;
    for (long k = 0; k < n;) {
        int c, d;
        k += next(a + k, &c);
        at += next(b + at, &d);
        if (c != d && (!(g->flags & REG_ICASE) || towlower(c) != towlower(d)))
            return -1;
    }
    return at;
}

/* Tries every way from octet start on. Returns 0, or REG_ESPACE. */
static int try_all(struct run *r, long start, struct stack *stack) {
    const struct program *g = r->g;
    const char *text = r->text;
    long *now = r->now;
    for (int k = 1; k < r->size; k++)
        now[k] = -1;
    now[0] = start;
    stack->n = 0;
    int at = 0;
    long i = start;
    for (;;) {
        const struct step *s = &g->steps[at];
        int c, length = next(text + i, &c);
        int goes = 1;
        int slot = -1;
        switch (s->op) {
        case I_CHARACTER: goes = c == s->x; break;
        case I_SET: goes = in_set(g, &g->sets[s->x], c); break;
        case I_ANY: goes = c != 0 && (c != '\n' || !(g->flags & REG_NEWLINE)); break;
        case I_BEGIN: goes = at_begin(g, text, i, r->flags); break;
        case I_END: goes = at_finish(g, text, i, r->flags); break;
        case I_SLOT: slot = s->x; break;
        case I_ENTER:
        case I_AGAIN: slot = r->slots + s->x; break;
        case I_LEAVE: goes = now[r->slots + s->x] != i; break;
        case I_BACK: {
            long from = now[g->tags + 1 + 2 * s->x], to = now[g->tags + 2 + 2 * s->x];
            long size = from >= 0 && to >= from ? same(g, text + from, text + i, to - from) : -1;
            goes = size >= 0;
            if (goes)
                i += size;
            break;
        }
        case I_MATCH:
            if (!r->found || i > r->best[r->slots]
                || (i == r->best[r->slots] && better(r, now, r->best) > 0)) {
                memcpy(r->best, now, r->slots * sizeof(long));
                r->best[r->slots] = i;
                r->found = 1;
            }
            goes = 0;
            break;
        }
        if (slot >= 0) {
            if (!push(stack, -slot - 1, now[slot]))
                return REG_ESPACE;
            now[slot] = s->op == I_ENTER ? -1 : i;
        }
        if (goes) {
            if (s->op <= I_SET)
                i += length;
            if (s->op == I_JUMP)
                at = s->x;
            else if (s->op == I_SPLIT) {
                if (!push(stack, s->y, i))
                    return REG_ESPACE;
                at = s->x;
            } else
                at++;
            continue;
        }
        for (;;) {
            if (stack->n == 0)
                return 0;
            const struct turn *t = &stack->turns[--stack->n];
            i = t->i;
            at = t->at;
            if (at >= 0)
                break;
            now[-at - 1] = i;
        }
    }
}

static int one_by_one(struct run *r, const char *text) {
    struct stack stack;
    memset(&stack, 0, sizeof stack);
    int err = 0;
    for (long i = 0; !r->found && err == 0;) {
        if (r->g->empty || has(r->g->first, (unsigned char)text[i]))
            err = try_all(r, i, &stack);
        if (text[i] == 0 || r->g->begins)
            break;
        int c;
        i += next(text + i, &c);
    }
    free(stack.turns);
    return err;
}

int regexec(const regex_t *re, const char *text, size_t n, regmatch_t *match, int flags) {
    const struct program *g = re->__program;
    if (g->flags & REG_NOSUB)
        n = 0;
    if (g->plain != NULL) {
        const char *found = strstr(text, g->plain);
        if (found == NULL)
            return REG_NOMATCH;
        for (size_t k = 0; k < n; k++) {
            match[k].rm_so = k == 0 ? found - text : -1;
            match[k].rm_eo = k == 0 ? match[k].rm_so + (regoff_t)strlen(g->plain) : -1;
        }
        return 0;
    }
    struct run r;
    memset(&r, 0, sizeof r);
    r.g = g;
    r.text = text;
    r.flags = flags;
    r.slots = n == 0 && !g->back ? 1 : 1 + g->tags + 2 * g->groups;
    r.size = r.slots == 1 ? 1 : r.slots + g->loops;
    /* One block for all: what is kept and what is taken over from it, where
       steps were seen, the way being followed, the best one, and the lists. */
    long most = g->back ? 0 : (long)g->n;
    long *room = malloc((2 * most * r.size + most + 2 * r.size + 1) * sizeof(long)
                        + 2 * most * sizeof(int));
    if (room == NULL)
        return REG_ESPACE;
    r.kept = room;
    r.seen = r.kept + 2 * most * r.size;
    r.now = r.seen + most;
    r.best = r.now + r.size;
    r.list = (int *)(r.best + r.size + 1);
    int err = 0;
    if (g->back)
        err = one_by_one(&r, text);
    else
        follow_all(&r, text);
    for (size_t k = 0; k < n && r.found; k++) {
        match[k].rm_so = -1;
        match[k].rm_eo = -1;
        const long *ends = r.best + 1 + g->tags + 2 * k;
        if (k == 0) {
            match[k].rm_so = r.best[0];
            match[k].rm_eo = r.best[r.slots];
        } else if (k < (size_t)g->groups && ends[0] >= 0 && ends[1] >= 0) {
            match[k].rm_so = ends[0];
            match[k].rm_eo = ends[1];
        }
    }
    int found = r.found;
    free(room);
    return err != 0 ? err : found ? 0 : REG_NOMATCH;
}

size_t regerror(int code, const regex_t *re, char *buf, size_t size) {
    static const char *const texts[] = {
        "no error",
        "no match",
        "not a regular expression",
        "[. .] or [= =] with something else than a character",
        "a class that does not exist in [: :]",
        "a backslash at the end",
        "a \\ and a number without a ( ) of that number before it",
        "[ without ]",
        "( or ) without the other",
        "{ without }",
        "something else than numbers in { }",
        "a range whose end is before its start",
        "it needs too much memory",
        "*, +, ? or { with nothing before it",
    };
    (void)re;
    const char *text = code >= 0 && code <= REG_BADRPT ? texts[code] : "an error of no known kind";
    size_t n = strlen(text) + 1;
    if (size > 0) {
        size_t m = n < size ? n : size;
        memcpy(buf, text, m - 1);
        buf[m - 1] = 0;
    }
    return n;
}
