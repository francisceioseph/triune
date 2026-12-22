/* awk: finds lines that a pattern describes and does something with each, as
   POSIX says (ADR-0097):

       awk [-F SEPARATOR] [-v NAME=VALUE]... (PROGRAM | -f FILE...) [FILE | NAME=VALUE]...

   The program is read into a tree, which is walked for each record. A value is a
   number, a string or both; a string is counted, and shared by those who hold
   it. A variable of a function that nobody has used yet may become an array of
   its caller's: it knows whose it is. Text is UTF-8 (ADR-0096): length, substr,
   index and match count characters. */
#include <ctype.h>
#include <errno.h>
#include <math.h>
#include <regex.h>
#include <setjmp.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include <utf8.h>
#include <wctype.h>

extern char **environ;

/* Values */

struct str {
    int refs;
    int length;
    char s[];
};

enum { NUMBER = 1, STRING = 2, LOOKS = 4, UNKNOWN = 8 };

/* What it is: a NUMBER, a STRING, or both if one was made from the other. With
   LOOKS it is a string that came from outside and looks like a number, which
   compares as one; with UNKNOWN nobody has asked yet whether it does. */
struct cell {
    int is;
    struct str *s;
    double n;
};

struct entry {
    struct entry *next;
    unsigned hash;
    struct str *key;
    struct cell value;
};

struct array {
    int count, size;
    struct entry **rows;
};

enum { UNSET, SCALAR, ARRAY };

/* A variable. One that is UNSET may be the parameter that was given another
   variable, which is UNSET too. */
struct slot {
    int kind;
    union {
        struct cell cell;
        struct array *array;
        struct slot *given;
    };
};

/* The program */

enum {
    /* tokens that are nodes too, or operators */
    END = 300, NEWLINE, NUM, STR, ERE, NAME, FUNC_NAME, BUILTIN, ADD_TO, SUB_FROM, MUL_BY, DIV_BY,
    MOD_BY, POW_BY, OR, AND, NO_MATCH, EQ, LE, GE, NE, INCR, DECR, APPEND,
    BEGIN_WORD, END_WORD, BREAK, CONTINUE, DELETE, DO, ELSE, EXIT, FOR, FUNCTION, GETLINE, IF, IN,
    NEXT, NEXT_FILE, PRINT, PRINTF, RETURN, WHILE,
    /* nodes only */
    GLOBAL, LOCAL, SPECIAL, FIELD, ELEMENT, ASSIGN, COND, CONCAT, NEG, PLUS, NOT, GROUP, MATCH,
    CALL, POST_INCR, POST_DECR, READ_FILE, READ_PIPE, BLOCK, EXPR, FOR_IN, DELETE_ALL, NOTHING
};

enum {
    ATAN2, CLOSE, COS, EXP, FFLUSH, GSUB, INDEX, INT, LENGTH, LOG, MATCH_AT, RAND, SIN, SPLIT,
    SPRINTF, SQRT, SRAND, SUB, SUBSTR, SYSTEM, TO_LOWER, TO_UPPER
};

struct regex {
    regex_t compiled;
    char *source;
    struct regex *next;
};

struct function {
    char *name;
    int parameters;
    int defined;
    int line;                       /* of the first call */
    struct node *body;
    struct function *next;
};

/* A node: its kind, up to four parts, and the next of a list. */
struct node {
    short kind;
    short line;
    int which;                      /* the variable, function or operator */
    struct node *a, *b, *c, *d;
    struct node *next;
    union {
        struct cell value;
        struct regex *regex;
        struct function *function;
    };
};

struct rule {
    struct node *pattern, *end;     /* end of a range */
    struct node *action;            /* NULL prints the record */
    int inside;
    struct rule *next;
};

static struct rule *begins, *rules, *ends;

/* The variables with a meaning, by their places in special. */
enum {
    V_ARGC, V_ARGV, V_CONVFMT, V_ENVIRON, V_FILENAME, V_FNR, V_FS, V_NF, V_NR, V_OFMT, V_OFS, V_ORS,
    V_RLENGTH, V_RS, V_RSTART, V_SUBSEP, SPECIALS
};
static const char *const special_names[SPECIALS] = {
    "ARGC", "ARGV", "CONVFMT", "ENVIRON", "FILENAME", "FNR", "FS", "NF", "NR", "OFMT", "OFS",
    "ORS", "RLENGTH", "RS", "RSTART", "SUBSEP",
};

struct global {
    char *name;
    struct slot slot;
};
static struct global **globals;     /* each stays where it is */
static int global_count;

static struct slot *frame;          /* the variables of the function that runs */
static int depth;

static int now_line;                /* of the program, for messages */

static void fail(const char *format, ...) {
    va_list ap;
    fflush(stdout);
    fprintf(stderr, "awk: ");
    if (now_line > 0)
        fprintf(stderr, "line %d: ", now_line);
    va_start(ap, format);
    vfprintf(stderr, format, ap);
    va_end(ap);
    fprintf(stderr, "\n");
    exit(2);
}

static void *get(size_t n) {
    void *p = calloc(1, n > 0 ? n : 1);
    if (p == NULL)
        fail("no memory");
    return p;
}

static void *grow(void *p, size_t n) {
    p = realloc(p, n);
    if (p == NULL)
        fail("no memory");
    return p;
}

/* Strings */

/* The string of no octets, which is never freed. */
static struct str *empty;

static struct str *room_for(int n) {
    struct str *s = malloc(sizeof *s + (size_t)n + 1);
    if (s == NULL)
        fail("no memory");
    s->refs = 1;
    s->length = n;
    s->s[n] = 0;
    return s;
}

static struct str *str_of(const char *p, int n) {
    if (n == 0) {
        empty->refs++;
        return empty;
    }
    struct str *s = room_for(n);
    memcpy(s->s, p, (size_t)n);
    return s;
}

static struct str *keep(struct str *s) {
    s->refs++;
    return s;
}

static void drop(struct str *s) {
    if (--s->refs == 0)
        free(s);
}

/* A string that is being written. */
struct text {
    char *p;
    int n, size;
};

static void need(struct text *t, int n) {
    if (t->n + n > t->size) {
        t->size = (t->n + n) * 2 + 32;
        t->p = grow(t->p, (size_t)t->size);
    }
}

static void add(struct text *t, const char *p, int n) {
    if (n == 0)
        return;
    need(t, n);
    memcpy(t->p + t->n, p, (size_t)n);
    t->n += n;
}

static void add_octet(struct text *t, int c) {
    need(t, 1);
    t->p[t->n++] = (char)c;
}

static struct str *taken(struct text *t) {
    struct str *s = str_of(t->p, t->n);
    free(t->p);
    return s;
}

/* Cells */

static struct cell unset = { NUMBER | STRING, NULL, 0 };

static void clear(struct cell *c) {
    if (c->is & STRING)
        drop(c->s);
}

static void set_number(struct cell *c, double n) {
    c->is = NUMBER;
    c->n = n;
}

/* Takes s over. */
static void set_string(struct cell *c, struct str *s, int is) {
    c->is = STRING | is;
    c->s = s;
}

static void copy(struct cell *to, const struct cell *from) {
    *to = *from;
    if (to->is & STRING)
        to->s->refs++;
}

/* The decimal number at the start of s, which has no hexadecimal digits, no "inf"
   and no "nan", as strtod would take; *end is after it, or s if there is none. */
static double number_at(const char *s, const char **end) {
    const char *p = s;
    while (isspace((unsigned char)*p))
        p++;
    const char *first = p;
    if (*p == '+' || *p == '-')
        p++;
    int digits = 0;
    long long whole = 0;
    while (isdigit((unsigned char)*p)) {
        whole = whole * 10 + (*p++ - '0');
        digits++;
    }
    if (digits > 0 && digits < 18 && *p != '.' && *p != 'e' && *p != 'E') {
        *end = p;                   /* as most are */
        return *first != '-' ? (double)whole : whole == 0 ? -0.0 : (double)-whole;
    }
    if (*p == '.') {
        p++;
        while (isdigit((unsigned char)*p)) {
            p++;
            digits++;
        }
    }
    if (digits == 0) {
        *end = s;
        return 0;
    }
    if (*p == 'e' || *p == 'E') {
        const char *q = p + 1;
        if (*q == '+' || *q == '-')
            q++;
        if (isdigit((unsigned char)*q)) {
            while (isdigit((unsigned char)*q))
                q++;
            p = q;
        }
    }
    *end = p;
    return strtod(first, NULL);
}

/* Finds whether a string from outside looks like a number. */
static void look(struct cell *c) {
    const char *end;
    if (!(c->is & UNKNOWN))
        return;
    c->is = STRING;
    double n = number_at(c->s->s, &end);
    if (end == c->s->s)
        return;
    while (isspace((unsigned char)*end))
        end++;
    if (end == c->s->s + c->s->length) {
        c->is = STRING | NUMBER | LOOKS;
        c->n = n;
    }
}

static double to_number(const struct cell *c) {
    const char *end;
    return c->is & NUMBER ? c->n : number_at(c->s->s, &end);
}

static struct str *from_number(double n, int format);

/* The string of a cell; the caller drops it. */
static struct str *to_string(const struct cell *c) {
    return c->is & STRING ? keep(c->s) : from_number(c->n, V_CONVFMT);
}

static int is_true(const struct cell *c) {
    if (c->is & UNKNOWN) {
        struct cell known = *c;
        look(&known);
        return known.is & NUMBER ? known.n != 0 : known.s->length > 0;
    }
    if ((c->is & NUMBER) && (!(c->is & STRING) || (c->is & LOOKS)))
        return c->n != 0;
    return c->s->length > 0;
}

/* Arrays */

static unsigned hash_of(const struct str *s) {
    unsigned h = (unsigned)s->length;
    for (int i = 0; i < s->length; i++)
        h = h * 31 + (unsigned char)s->s[i];
    return h;
}

static struct array *new_array(void) {
    struct array *a = get(sizeof *a);
    a->size = 16;
    a->rows = get((size_t)a->size * sizeof *a->rows);
    return a;
}

/* Where the pointer to the entry of key is, or would be. */
static struct entry **place_of(struct array *a, const struct str *key, unsigned hash) {
    struct entry **at = &a->rows[hash % (unsigned)a->size];
    while (*at && ((*at)->hash != hash || (*at)->key->length != key->length
                   || memcmp((*at)->key->s, key->s, (size_t)key->length) != 0))
        at = &(*at)->next;
    return at;
}

static struct cell *element(struct array *a, struct str *key) {
    unsigned hash = hash_of(key);
    struct entry **at = place_of(a, key, hash);
    if (*at)
        return &(*at)->value;
    if (a->count >= a->size) {
        int size = a->size * 4;
        struct entry **rows = get((size_t)size * sizeof *rows);
        for (int i = 0; i < a->size; i++) {
            struct entry *next;
            for (struct entry *e = a->rows[i]; e; e = next) {
                next = e->next;
                e->next = rows[e->hash % (unsigned)size];
                rows[e->hash % (unsigned)size] = e;
            }
        }
        free(a->rows);
        a->rows = rows;
        a->size = size;
        at = place_of(a, key, hash);
    }
    struct entry *e = get(sizeof *e);
    e->hash = hash;
    e->key = keep(key);
    copy(&e->value, &unset);
    *at = e;
    a->count++;
    return &e->value;
}

static void remove_from(struct array *a, const struct str *key) {
    struct entry **at = place_of(a, key, hash_of(key));
    struct entry *e = *at;
    if (e == NULL)
        return;
    *at = e->next;
    drop(e->key);
    clear(&e->value);
    free(e);
    a->count--;
}

static void remove_all(struct array *a) {
    for (int i = 0; i < a->size; i++) {
        struct entry *next;
        for (struct entry *e = a->rows[i]; e; e = next) {
            next = e->next;
            drop(e->key);
            clear(&e->value);
            free(e);
        }
        a->rows[i] = NULL;
    }
    a->count = 0;
}

/* Variables */

static struct cell *special(int which) {
    return &globals[which]->slot.cell;
}

static struct str *special_string(int which) {
    return to_string(special(which));
}

static struct str *from_number(double n, int format) {
    char buf[400];
    if (n > -1e18 && n < 1e18 && n == (double)(long long)n) {
        /* Digits from the last to the first: most numbers come this way. */
        long long v = (long long)n;
        unsigned long long left = v < 0 ? 0ULL - (unsigned long long)v : (unsigned long long)v;
        int at = sizeof buf;
        do {
            unsigned part = (unsigned)(left % 1000000000);
            left /= 1000000000;
            for (int i = 0; i < 9 && (part > 0 || left > 0 || i == 0); i++) {
                buf[--at] = (char)('0' + part % 10);
                part /= 10;
            }
        } while (left > 0);
        if (v < 0)
            buf[--at] = '-';
        return str_of(buf + at, (int)sizeof buf - at);
    }
    if (n != n)
        return str_of(signbit(n) ? "-nan" : "nan", signbit(n) ? 4 : 3);
    if (n - n != 0)
        return str_of(n < 0 ? "-inf" : "inf", n < 0 ? 4 : 3);
    if (n == floor(n))
        return str_of(buf, snprintf(buf, sizeof buf, "%.0f", n));
    const struct cell *c = special(format);
    int size = snprintf(buf, sizeof buf, c->is & STRING ? c->s->s : "%.6g", n);
    return str_of(buf, size < (int)sizeof buf ? size : (int)sizeof buf - 1);
}

static struct slot *slot_of(const struct node *v) {
    return v->kind == LOCAL ? &frame[v->which] : &globals[v->which]->slot;
}

static const char *name_of(const struct node *v) {
    return v->kind == LOCAL ? "a parameter" : globals[v->which]->name;
}

static struct array *array_of(const struct node *v) {
    struct slot *s = slot_of(v);
    if (s->kind == UNSET) {
        /* It becomes one for all that it was given through. */
        struct slot *from = s;
        while (from->kind == UNSET && from->given)
            from = from->given;
        if (from->kind == SCALAR)
            fail("%s is not an array", name_of(v));
        struct array *a = from->kind == ARRAY ? from->array : new_array();
        for (;;) {
            struct slot *up = s->kind == UNSET ? s->given : NULL;
            s->kind = ARRAY;
            s->array = a;
            if (up == NULL)
                break;
            s = up;
        }
        return a;
    }
    if (s->kind != ARRAY)
        fail("%s is not an array", name_of(v));
    return s->array;
}

static struct cell *scalar_of(const struct node *v) {
    struct slot *s = slot_of(v);
    if (s->kind != SCALAR) {
        if (s->kind == ARRAY)
            fail("%s is an array", name_of(v));
        s->kind = SCALAR;
        copy(&s->cell, &unset);
    }
    return &s->cell;
}

/* Expressions */

/* The source of awk's expression p as regcomp takes it: awk has \n, \/, \" and
   \101 in one, and a \ in brackets too. */
static char *translated(const char *p, int n) {
    struct text out = { 0 };
    int inside = 0;                 /* in brackets */
    int close = 0, dash = 0, caret = 0;
    for (int i = 0; i < n; i++) {
        int c = (unsigned char)p[i];
        if (inside && c == '[' && i + 1 < n && (p[i + 1] == ':' || p[i + 1] == '.' || p[i + 1] == '=')) {
            int e = i + 2;
            while (e + 1 < n && !(p[e] == p[i + 1] && p[e + 1] == ']'))
                e++;
            if (e + 1 < n) {
                add(&out, p + i, e + 2 - i);
                i = e + 1;
                continue;
            }
        }
        if (c != '\\' || i + 1 == n) {
            if (!inside && c == '[') {
                inside = 1;
                close = dash = caret = 0;
                add_octet(&out, c);
                if (i + 1 < n && p[i + 1] == '^')
                    add_octet(&out, p[++i]);
                if (i + 1 < n && p[i + 1] == ']')
                    add_octet(&out, p[++i]);
                continue;
            }
            if (inside && c == ']') {
                if (caret)
                    add_octet(&out, '^');
                if (dash)
                    add_octet(&out, '-');
                inside = 0;
            }
            add_octet(&out, c);
            continue;
        }
        c = (unsigned char)p[++i];
        const char *known = strchr("n\nt\tr\ra\ab\bf\fv\v", c);
        if (c >= '0' && c <= '7') {
            int v = 0;
            int k = 0;
            for (; k < 3 && i < n && p[i] >= '0' && p[i] <= '7'; k++)
                v = v * 8 + (p[i++] - '0');
            i--;
            c = v & 255;
        } else if (isalpha(c) && known) {
            c = known[1];
        } else if (!inside && isalpha(c)) {
            add_octet(&out, '\\');  /* what it may mean to regcomp */
            add_octet(&out, c);
            continue;
        }
        if (!inside) {
            if (strchr("\\.[]()*+?{}|^$", c) && c != 0)
                add_octet(&out, '\\');
            add_octet(&out, c);
        } else if (c == ']') {
            close = 1;              /* it must come first */
        } else if (c == '-') {
            dash = 1;               /* and these last */
        } else if (c == '^') {
            caret = 1;
        } else {
            add_octet(&out, c);
        }
        if (close == 1) {
            int at = out.n;
            while (out.p[at - 1] != '[')
                at--;
            if (out.p[at] == '^')
                at++;
            if (at == out.n || out.p[at] != ']') {
                need(&out, 1);
                memmove(out.p + at + 1, out.p + at, (size_t)(out.n - at));
                out.p[at] = ']';
                out.n++;
            }
            close = 2;
        }
    }
    add_octet(&out, 0);
    return out.p;
}

static struct regex *compiled(const char *p, int n) {
    static struct regex *known[64];
    unsigned h = (unsigned)n;
    for (int i = 0; i < n; i++)
        h = h * 31 + (unsigned char)p[i];
    struct regex **row = &known[h % 64];
    for (struct regex *r = *row; r; r = r->next) {
        if (strncmp(r->source, p, (size_t)n) == 0 && r->source[n] == 0)
            return r;
    }
    struct regex *r = get(sizeof *r);
    r->source = strndup(p, (size_t)n);
    char *source = translated(p, n);
    int code = regcomp(&r->compiled, source, REG_EXTENDED);
    if (code != 0) {
        char why[100];
        regerror(code, &r->compiled, why, sizeof why);
        fail("/%s/: %s", r->source, why);
    }
    free(source);
    r->next = *row;
    *row = r;
    return r;
}

static int finds(const struct regex *r, const char *s) {
    return regexec(&r->compiled, s, 0, NULL, 0) == 0;
}

/* The record */

static struct cell record;          /* $0 */
static struct cell *fields;         /* $1 is fields[1] */
static int field_count, field_room;
static int is_split = 1;            /* the fields are those of the record */
static int is_joined = 1;           /* the record is that of the fields */

static void add_field(const char *p, int n) {
    if (++field_count >= field_room) {
        field_room = field_room * 2 + 32;
        fields = grow(fields, (size_t)field_room * sizeof *fields);
    }
    set_string(&fields[field_count], str_of(p, n), UNKNOWN);
}

/* Gives each part of the n octets at s to add, as separator says. With lines a
   new line separates too. */
static void divide(const char *s, int n, const struct str *separator, const struct regex *r,
                   int lines, void (*add)(const char *, int)) {
    int c = separator->length == 1 ? (unsigned char)separator->s[0] : 0;
    int i = 0;
    if (r == NULL && c == ' ') {
        for (;;) {
            while (i < n && (s[i] == ' ' || s[i] == '\t' || s[i] == '\n'))
                i++;
            if (i == n)
                return;
            int from = i;
            while (i < n && s[i] != ' ' && s[i] != '\t' && s[i] != '\n')
                i++;
            add(s + from, i - from);
        }
    }
    if (n == 0)
        return;
    if (r == NULL && separator->length == 0) {
        while (i < n) {             /* POSIX leaves it open: each character */
            int end = utf8_after(s, n, i);
            add(s + i, end - i);
            i = end;
        }
        return;
    }
    if (r == NULL && separator->length == 1) {
        int from = 0;
        for (; i < n; i++) {
            if ((unsigned char)s[i] == c || (lines && s[i] == '\n')) {
                add(s + from, i - from);
                from = i + 1;
            }
        }
        add(s + from, n - from);
        return;
    }
    if (r == NULL)
        r = compiled(separator->s, separator->length);
    int from = 0;
    regmatch_t m[1];
    while (i < n && regexec(&r->compiled, s + i, 1, m, i > 0 ? REG_NOTBOL : 0) == 0) {
        int start = i + (int)m[0].rm_so;
        int end = i + (int)m[0].rm_eo;
        const char *new_line = lines ? memchr(s + from, '\n', (size_t)(start - from)) : NULL;
        if (new_line) {
            start = (int)(new_line - s);
            end = start + 1;
        }
        if (end == start) {         /* nothing separates nothing */
            i = utf8_after(s, n, start);
            continue;
        }
        add(s + from, start - from);
        from = i = end;
    }
    while (lines) {
        const char *new_line = memchr(s + from, '\n', (size_t)(n - from));
        if (new_line == NULL)
            break;
        add(s + from, (int)(new_line - s) - from);
        from = (int)(new_line - s) + 1;
    }
    add(s + from, n - from);
}

static struct str *record_separator;    /* FS as it was when the record was read */
static int by_paragraph;                /* and whether RS was empty */

static void split_record(void) {
    if (is_split)
        return;
    is_split = 1;
    for (int i = 1; i <= field_count; i++)
        clear(&fields[i]);
    field_count = 0;
    struct str *s = to_string(&record);
    divide(s->s, s->length, record_separator, NULL, by_paragraph, add_field);
    drop(s);
    clear(special(V_NF));
    set_number(special(V_NF), field_count);
}

static void join_record(void) {
    if (is_joined)
        return;
    is_joined = 1;
    struct text t = { 0 };
    struct str *between = special_string(V_OFS);
    for (int i = 1; i <= field_count; i++) {
        struct str *s = to_string(&fields[i]);
        if (i > 1)
            add(&t, between->s, between->length);
        add(&t, s->s, s->length);
        drop(s);
    }
    drop(between);
    clear(&record);
    set_string(&record, taken(&t), UNKNOWN);
}

/* Takes s over. */
static void set_record(struct str *s) {
    clear(&record);
    set_string(&record, s, UNKNOWN);
    is_split = 0;
    is_joined = 1;
    if (record_separator)
        drop(record_separator);
    record_separator = special_string(V_FS);
    const struct cell *rs = special(V_RS);
    by_paragraph = (rs->is & STRING) && rs->s->length == 0;
}

static void set_field_count(int n) {
    split_record();
    if (n < 0)
        fail("NF cannot be %d", n);
    while (field_count > n)
        clear(&fields[field_count--]);
    while (field_count < n)
        add_field("", 0);
    clear(special(V_NF));
    set_number(special(V_NF), n);
    is_joined = 0;
}

static struct cell *field(double which) {
    if (!(which >= 0 && which < 1e6))
        fail("there is no field %g", which);
    int n = (int)which;
    if (n == 0) {
        join_record();
        return &record;
    }
    split_record();
    return n <= field_count ? &fields[n] : NULL;
}

/* Streams */

struct stream {
    struct stream *next;
    struct str *name;
    int kind;                       /* '>', '|', or '<' and '-' to read a file and a command */
    FILE *f;
    char *buf;                      /* what was read and not taken: from start to end */
    int start, end, size;
    int ended;
};

static struct stream *streams;

static int status_of(int status) {
    return status == -1 ? -1 : WIFEXITED(status) ? WEXITSTATUS(status) : 256 + WTERMSIG(status);
}

static int close_stream(struct stream *s) {
    int status = 0;
    if (s->kind == '|' || s->kind == '-')
        status = status_of(pclose(s->f));
    else if (s->f == stdout || s->f == stderr)
        status = fflush(s->f);
    else if (s->f != stdin)
        status = fclose(s->f);
    struct stream **at = &streams;
    while (*at != s)
        at = &(*at)->next;
    *at = s->next;
    drop(s->name);
    free(s->buf);
    free(s);
    return status;
}

static void close_all(void) {
    if (fflush(stdout) != 0)
        fail("cannot write: %s", strerror(errno));
    while (streams)
        close_stream(streams);
}

/* Shows what was written, before another program writes or is asked. */
static void flush_all(void) {
    fflush(stdout);
    for (struct stream *s = streams; s; s = s->next) {
        if (s->kind == '>' || s->kind == '|')
            fflush(s->f);
    }
}

/* The stream of a name, which kind says how to open: '>', 'a' to append, '|', '<'
   or '-'. NULL if a file to read cannot be opened. */
static struct stream *stream_of(struct str *name, int kind) {
    int as = kind == 'a' ? '>' : kind;
    for (struct stream *s = streams; s; s = s->next) {
        if (s->kind == as && s->name->length == name->length
            && memcmp(s->name->s, name->s, (size_t)name->length) == 0)
            return s;
    }
    flush_all();
    FILE *f;
    const char *n = name->s;
    if (kind == '|' || kind == '-')
        f = popen(n, kind == '|' ? "w" : "r");
    else if (kind == '<' && strcmp(n, "-") == 0)
        f = stdin;
    else if (kind != '<' && strcmp(n, "/dev/stdout") == 0)
        f = stdout;
    else if (kind != '<' && strcmp(n, "/dev/stderr") == 0)
        f = stderr;
    else
        f = fopen(n, kind == '<' ? "r" : kind == 'a' ? "a" : "w");
    if (f == NULL) {
        if (kind == '<')
            return NULL;
        fail("%s: %s", n, strerror(errno));
    }
    struct stream *s = get(sizeof *s);
    s->name = keep(name);
    s->kind = as;
    s->f = f;
    s->next = streams;
    streams = s;
    return s;
}

/* Reads more octets into the buffer; 0 at the end. */
static int fill(struct stream *s) {
    if (s->ended)
        return 0;
    if (s->start > 0) {
        memmove(s->buf, s->buf + s->start, (size_t)(s->end - s->start));
        s->end -= s->start;
        s->start = 0;
    }
    if (s->end + 1025 > s->size) {
        s->size = s->size * 2 + 2100;
        s->buf = grow(s->buf, (size_t)s->size);
    }
    ssize_t n = read(fileno(s->f), s->buf + s->end, 1024);
    if (n < 0) {
        if (errno == EINTR)
            return fill(s);
        now_line = 0;
        fail("%s: %s", s->name->s, strerror(errno));
    }
    s->end += (int)n;
    s->ended = n == 0;
    return n > 0;
}

/* The next record of s, as RS divides it, or NULL at the end. */
static struct str *read_record(struct stream *s) {
    struct str *rs = special_string(V_RS);
    int paragraph = rs->length == 0;
    int c = paragraph ? '\n' : (unsigned char)rs->s[0];
    int from = 0;                   /* what was looked at already */
    int end = -1, after = 0;        /* of the record, and of what ends it */
    if (paragraph) {
        for (;;) {                  /* the empty lines before it */
            while (s->start < s->end && s->buf[s->start] == '\n')
                s->start++;
            if (s->start < s->end || !fill(s))
                break;
        }
    }
    const struct regex *r = rs->length > 1 ? compiled(rs->s, rs->length) : NULL;
    while (end < 0) {
        int n = s->end - s->start;
        const char *p = s->buf + s->start;
        if (r) {
            regmatch_t m[1];
            if (n > 0) {
                s->buf[s->end] = 0;
                /* One that goes to the end of what was read may go on. */
                if (regexec(&r->compiled, p, 1, m, 0) == 0 && m[0].rm_eo > m[0].rm_so
                    && ((int)m[0].rm_eo < n || s->ended)) {
                    end = (int)m[0].rm_so;
                    after = (int)m[0].rm_eo;
                    break;
                }
            }
        } else {
            const char *q;
            while (from < n && (q = memchr(p + from, c, (size_t)(n - from)))) {
                int at = (int)(q - p);
                if (paragraph && at + 1 == n && !s->ended) {
                    from = at;
                    break;
                }
                if (!paragraph || (at + 1 < n && p[at + 1] == '\n')) {
                    end = at;
                    after = at + 1 + paragraph;
                    break;
                }
                from = at + 1;
            }
            if (end >= 0)
                break;
            if (!paragraph)
                from = n;
        }
        if (!fill(s)) {
            n = s->end - s->start;
            if (n == 0 && s->ended) {
                drop(rs);
                return NULL;
            }
            if (r && end < 0) {     /* once more, now that nothing follows */
                regmatch_t m[1];
                s->buf[s->end] = 0;
                if (regexec(&r->compiled, s->buf + s->start, 1, m, 0) == 0 && m[0].rm_eo > m[0].rm_so) {
                    end = (int)m[0].rm_so;
                    after = (int)m[0].rm_eo;
                    break;
                }
            }
            end = after = n;
            if (paragraph && end > 0 && s->buf[s->start + end - 1] == '\n')
                end--;
        }
    }
    struct str *found = str_of(s->buf + s->start, end);
    s->start += after;
    drop(rs);
    return found;
}

/* The files that ARGV names */

static struct stream *input;
static int argument = 1;
static int read_any;                /* a file was named, or standard input read */

static void set_special(int which, const struct cell *v);

static void set_scalar(struct slot *s, const struct cell *v) {
    struct cell old = s->cell;
    copy(&s->cell, v);
    clear(&old);
}

static struct str *unescaped(const char *p, int n);

/* Does NAME=VALUE; returns whether it is that. */
static int assign_operand(const char *text) {
    const char *p = text;
    if (!isalpha((unsigned char)*p) && *p != '_')
        return 0;
    while (isalnum((unsigned char)*p) || *p == '_')
        p++;
    if (*p != '=')
        return 0;
    struct cell v;
    set_string(&v, unescaped(p + 1, (int)strlen(p + 1)), UNKNOWN);
    for (int i = 0; i < global_count; i++) {
        if ((int)strlen(globals[i]->name) == p - text && strncmp(globals[i]->name, text, (size_t)(p - text)) == 0) {
            if (globals[i]->slot.kind == ARRAY)
                fail("%s is an array", globals[i]->name);
            if (i < SPECIALS) {
                set_special(i, &v);
            } else {
                if (globals[i]->slot.kind == UNSET) {
                    globals[i]->slot.kind = SCALAR;
                    copy(&globals[i]->slot.cell, &unset);
                }
                set_scalar(&globals[i]->slot, &v);
            }
        }
    }
    clear(&v);
    return 1;
}

static int next_input(void) {
    if (input) {
        close_stream(input);
        input = NULL;
    }
    struct array *argv = globals[V_ARGV]->slot.array;
    while (argument < (int)to_number(special(V_ARGC))) {
        char key[16];
        struct str *k = str_of(key, snprintf(key, sizeof key, "%d", argument++));
        struct entry *e = *place_of(argv, k, hash_of(k));
        drop(k);
        if (e == NULL)
            continue;
        struct str *name = to_string(&e->value);
        if (name->length == 0 || assign_operand(name->s)) {
            drop(name);
            continue;
        }
        read_any = 1;
        struct cell v;
        set_string(&v, keep(name), 0);
        set_scalar(&globals[V_FILENAME]->slot, &v);
        clear(&v);
        input = stream_of(name, '<');
        if (input == NULL) {
            now_line = 0;
            fail("%s: %s", name->s, strerror(errno));
        }
        drop(name);
        set_number(special(V_FNR), 0);
        return 1;
    }
    if (read_any)
        return 0;
    read_any = 1;
    struct str *name = str_of("-", 1);
    input = stream_of(name, '<');
    drop(name);
    return 1;
}

static struct str *next_record(void) {
    for (;;) {
        if (input == NULL && !next_input())
            return NULL;
        struct str *s = read_record(input);
        if (s)
            return s;
        if (!next_input())
            return NULL;
    }
}

static void count_up(int which) {
    struct cell *c = special(which);
    double n = to_number(c) + 1;
    clear(c);
    set_number(c, n);
}

/* Reading the program */

static const char *source;          /* where the next token begins */
static int line = 1;
static int token, last_token;
static struct cell token_value;     /* of a number or a string */
static struct text token_text;      /* the letters of a name, or of an expression */
static int token_which;             /* the function of BUILTIN */

static const struct {
    const char *word;
    int token, which;
} words[] = {
    { "BEGIN", BEGIN_WORD }, { "END", END_WORD }, { "break", BREAK }, { "continue", CONTINUE },
    { "delete", DELETE }, { "do", DO }, { "else", ELSE }, { "exit", EXIT }, { "for", FOR },
    { "func", FUNCTION }, { "function", FUNCTION }, { "getline", GETLINE }, { "if", IF },
    { "in", IN }, { "next", NEXT }, { "nextfile", NEXT_FILE }, { "print", PRINT },
    { "printf", PRINTF }, { "return", RETURN }, { "while", WHILE },
    { "atan2", BUILTIN, ATAN2 }, { "close", BUILTIN, CLOSE }, { "cos", BUILTIN, COS },
    { "exp", BUILTIN, EXP }, { "fflush", BUILTIN, FFLUSH }, { "gsub", BUILTIN, GSUB },
    { "index", BUILTIN, INDEX }, { "int", BUILTIN, INT }, { "length", BUILTIN, LENGTH },
    { "log", BUILTIN, LOG }, { "match", BUILTIN, MATCH_AT }, { "rand", BUILTIN, RAND },
    { "sin", BUILTIN, SIN }, { "split", BUILTIN, SPLIT }, { "sprintf", BUILTIN, SPRINTF },
    { "sqrt", BUILTIN, SQRT }, { "srand", BUILTIN, SRAND }, { "sub", BUILTIN, SUB },
    { "substr", BUILTIN, SUBSTR }, { "system", BUILTIN, SYSTEM },
    { "tolower", BUILTIN, TO_LOWER }, { "toupper", BUILTIN, TO_UPPER },
};

/* The octet that the letters after a \ at *p stand for; *p is after them. What
   means nothing stands for itself, with its \. */
static void escape(struct text *t, const char **p, const char *end) {
    const char *known = "n\nt\tr\ra\ab\bf\fv\v\\\\\"\"//";
    int c = **p;
    if (c >= '0' && c <= '7') {
        int v = 0;
        for (int k = 0; k < 3 && *p < end && **p >= '0' && **p <= '7'; k++)
            v = v * 8 + (*(*p)++ - '0');
        add_octet(t, v & 255);
        return;
    }
    (*p)++;
    for (int i = 0; known[i]; i += 2) {
        if (known[i] == c) {
            add_octet(t, known[i + 1]);
            return;
        }
    }
    add_octet(t, '\\');
    add_octet(t, c);
}

static struct str *unescaped(const char *p, int n) {
    struct text t = { 0 };
    const char *end = p + n;
    while (p < end) {
        int c = *p++;
        if (c == '\\' && p < end)
            escape(&t, &p, end);
        else
            add_octet(&t, c);
    }
    return taken(&t);
}

static void wrong(const char *what) {
    now_line = line;
    fail("%s", what);
}

static int read_token(void) {
    const char *p = source;
    for (;;) {
        while (*p == ' ' || *p == '\t' || *p == '\r')
            p++;
        if (*p == '\\' && (p[1] == '\n' || (p[1] == '\r' && p[2] == '\n'))) {
            p += p[1] == '\n' ? 2 : 3;
            line++;
        } else if (*p == '#') {
            while (*p && *p != '\n')
                p++;
        } else {
            break;
        }
    }
    int c = (unsigned char)*p;
    token_text.n = 0;
    if (c == 0) {
        source = p;
        return END;
    }
    if (c == '\n') {
        line++;
        source = p + 1;
        return NEWLINE;
    }
    if (isdigit(c) || (c == '.' && isdigit((unsigned char)p[1]))) {
        set_number(&token_value, number_at(p, &source));
        return NUM;
    }
    if (isalpha(c) || c == '_') {
        const char *from = p;
        while (isalnum((unsigned char)*p) || *p == '_')
            p++;
        source = p;
        add(&token_text, from, (int)(p - from));
        add_octet(&token_text, 0);
        for (int i = 0; i < (int)(sizeof words / sizeof words[0]); i++) {
            if (strcmp(words[i].word, token_text.p) == 0) {
                token_which = words[i].which;
                return words[i].token;
            }
        }
        return *p == '(' ? FUNC_NAME : NAME;
    }
    p++;
    if (c == '"') {
        while (*p != '"') {
            if (*p == 0 || *p == '\n')
                wrong("a string has no end");
            if (*p == '\\' && p[1] == '\n') {
                p += 2;
                line++;
            } else if (*p == '\\' && p[1]) {
                p++;
                escape(&token_text, &p, p + strlen(p));
            } else {
                add_octet(&token_text, *p++);
            }
        }
        source = p + 1;
        set_string(&token_value, str_of(token_text.p, token_text.n), 0);
        return STR;
    }
    static const struct {
        char text[4];
        int token;
    } signs[] = {
        { "+=", ADD_TO }, { "-=", SUB_FROM }, { "*=", MUL_BY }, { "/=", DIV_BY }, { "%=", MOD_BY },
        { "^=", POW_BY }, { "**=", POW_BY }, { "**", '^' }, { "||", OR }, { "&&", AND },
        { "!~", NO_MATCH }, { "==", EQ }, { "<=", LE }, { ">=", GE }, { "!=", NE }, { "++", INCR },
        { "--", DECR }, { ">>", APPEND },
    };
    for (int i = 0; i < (int)(sizeof signs / sizeof signs[0]); i++) {
        size_t n = strlen(signs[i].text);
        if (strncmp(p - 1, signs[i].text, n) == 0) {
            source = p - 1 + n;
            return signs[i].token;
        }
    }
    source = p;
    if (!strchr("{}()[];,+-*/%^!><|?:~$=", c)) {
        now_line = line;
        fail("what is '%c'?", c);
    }
    return c;
}

static void advance(void) {
    last_token = token;
    token = read_token();
}

/* After a /, which may begin an expression: takes it whole. */
static void read_expression(void) {
    const char *p = source;
    int inside = 0;
    token_text.n = 0;
    if (token == DIV_BY)
        add_octet(&token_text, '=');
    for (;; p++) {
        if (*p == 0 || *p == '\n')
            wrong("an expression has no end");
        if (*p == '/' && !inside)
            break;
        if (*p == '\\' && p[1] && p[1] != '\n') {
            if (p[1] != '/')
                add_octet(&token_text, *p);
            p++;
        } else if (*p == '[' && !inside) {
            /* A ] just after it is one of the set. */
            const char *q = p + 1;
            if (*q == '^')
                q++;
            const char *close = *q ? strchr(q + 1, ']') : NULL;
            const char *end = strchr(p, '\n');
            inside = close && (end == NULL || close < end);
            if (inside && *q == ']') {
                add(&token_text, p, (int)(q - p));
                p = q;
            }
        } else if (*p == ']') {
            inside = 0;
        }
        add_octet(&token_text, *p);
    }
    source = p + 1;
    token = ERE;
}

static struct node *node(int kind, struct node *a, struct node *b) {
    struct node *n = get(sizeof *n);
    n->kind = (short)kind;
    n->line = (short)line;
    n->a = a;
    n->b = b;
    return n;
}

static struct node *node_which(int kind, int which, struct node *a, struct node *b) {
    struct node *n = node(kind, a, b);
    n->which = which;
    return n;
}

static void unexpected(void) {
    now_line = token == NEWLINE ? line - 1 : line;
    const char *p = source;
    while (p[0] && p[0] != '\n' && p < source + 20)
        p++;
    if (token == END)
        fail("the program ends too soon");
    else if (token == NEWLINE)
        fail("the line ends too soon");
    fail("this does not belong here, before '%.*s'", (int)(p - source), source);
}

static void expect(int t) {
    if (token != t)
        unexpected();
    advance();
}

static void skip_lines(void) {
    while (token == NEWLINE)
        advance();
}

static void skip_ends(void) {
    while (token == NEWLINE || token == ';')
        advance();
}

static struct function *functions;
static char **parameters;           /* of the function that is read */
static int parameter_count;
static int in_function, loops;
static int no_in, no_greater;       /* these do not go on an expression here */
static const char *print_list;      /* what follows print (, where a list may be */

static struct function *function_named(const char *name) {
    for (struct function *f = functions; f; f = f->next) {
        if (strcmp(f->name, name) == 0)
            return f;
    }
    struct function *f = get(sizeof *f);
    f->name = strdup(name);
    f->line = line;
    f->next = functions;
    functions = f;
    return f;
}

static int global_named(const char *name) {
    for (int i = 0; i < global_count; i++) {
        if (strcmp(globals[i]->name, name) == 0)
            return i;
    }
    globals = grow(globals, (size_t)(global_count + 1) * sizeof *globals);
    globals[global_count] = get(sizeof **globals);
    globals[global_count]->name = strdup(name);
    return global_count++;
}

static struct node *variable(const char *name) {
    for (int i = 0; i < parameter_count; i++) {
        if (strcmp(parameters[i], name) == 0)
            return node_which(LOCAL, i, NULL, NULL);
    }
    int i = global_named(name);
    return node_which(i < SPECIALS ? SPECIAL : GLOBAL, i, NULL, NULL);
}

static struct node *expression(void);
static struct node *unary(void);

static int is_place(const struct node *n) {
    return n->kind == GLOBAL || n->kind == LOCAL || n->kind == SPECIAL || n->kind == FIELD
           || n->kind == ELEMENT;
}

/* Expressions with a comma between them, as a list; *n is how many. */
static struct node *list(int *n) {
    struct node *first = NULL;
    struct node **end = &first;
    *n = 0;
    for (;;) {
        *end = expression();
        end = &(*end)->next;
        ++*n;
        if (token != ',')
            return first;
        advance();
        skip_lines();
    }
}

/* In ( ) or [ ], everything goes on an expression again. */
static struct node *list_inside(int *n) {
    int in = no_in, greater = no_greater;
    no_in = no_greater = 0;
    struct node *l = list(n);
    no_in = in;
    no_greater = greater;
    return l;
}

/* A variable, an element of one, or a field, or NULL. */
static struct node *place(void) {
    if (token == NAME) {
        struct node *v = variable(token_text.p);
        advance();
        if (token != '[')
            return v;
        advance();
        int n;
        struct node *index = list_inside(&n);
        expect(']');
        return node(ELEMENT, v, index);
    }
    if (token == '$') {
        advance();
        struct node *which;
        if (token == INCR || token == DECR) {
            int kind = token;
            advance();
            struct node *p = place();
            if (p == NULL)
                unexpected();
            which = node(kind, p, NULL);
        } else if (token == '-' || token == '+' || token == '!') {
            which = unary();
        } else if (token == NAME || token == '$') {
            which = place();
        } else {
            struct node *primary(void);
            which = primary();
        }
        return node(FIELD, which, NULL);
    }
    return NULL;
}

/* Whether what a function gets at place i is an expression to match, and not
   whether it matches the record. */
static int takes_expression(int which, int i) {
    return (which == SPLIT && i == 2) || (which == MATCH_AT && i == 1)
           || ((which == SUB || which == GSUB) && i == 0);
}

static struct node *match_record(struct node *n) {
    return n->kind == ERE ? node(MATCH, NULL, n) : n;
}

static struct node *builtin(void) {
    static const signed char least[] = {
        [ATAN2] = 2, [CLOSE] = 1, [COS] = 1, [EXP] = 1, [FFLUSH] = 0, [GSUB] = 2, [INDEX] = 2,
        [INT] = 1, [LENGTH] = 0, [LOG] = 1, [MATCH_AT] = 2, [RAND] = 0, [SIN] = 1, [SPLIT] = 2,
        [SPRINTF] = 1, [SQRT] = 1, [SRAND] = 0, [SUB] = 2, [SUBSTR] = 2, [SYSTEM] = 1,
        [TO_LOWER] = 1, [TO_UPPER] = 1,
    };
    static const signed char most[] = {
        [ATAN2] = 2, [CLOSE] = 1, [COS] = 1, [EXP] = 1, [FFLUSH] = 1, [GSUB] = 3, [INDEX] = 2,
        [INT] = 1, [LENGTH] = 1, [LOG] = 1, [MATCH_AT] = 2, [RAND] = 0, [SIN] = 1, [SPLIT] = 3,
        [SPRINTF] = 127, [SQRT] = 1, [SRAND] = 1, [SUB] = 3, [SUBSTR] = 3, [SYSTEM] = 1,
        [TO_LOWER] = 1, [TO_UPPER] = 1,
    };
    int which = token_which;
    int n = 0;
    struct node *call = node_which(BUILTIN, which, NULL, NULL);
    advance();
    if (token == '(') {
        advance();
        skip_lines();
        if (token != ')') {
            struct node **end = &call->a;
            int in = no_in, greater = no_greater;
            no_in = no_greater = 0;
            for (;; n++) {
                /* A list of its own for each, for next must stay free. */
                struct node *one = expression();
                *end = takes_expression(which, n) ? one : match_record(one);
                end = &(*end)->next;
                if (token != ',')
                    break;
                advance();
                skip_lines();
            }
            n++;
            no_in = in;
            no_greater = greater;
        }
        skip_lines();
        expect(')');
    } else if (which != LENGTH) {
        unexpected();
    }
    call->b = NULL;
    if (n < least[which] || n > most[which]) {
        now_line = call->line;
        fail("a function gets %d arguments", n);
    }
    if (which == SPLIT && call->a->next->kind != GLOBAL && call->a->next->kind != LOCAL)
        wrong("split puts its parts in an array");
    if ((which == SUB || which == GSUB) && n == 3 && !is_place(call->a->next->next))
        wrong("sub changes a variable, a field or an element");
    return call;
}

struct node *primary(void) {
    struct node *n;
    if (token == '/' || token == DIV_BY) {
        read_expression();
        n = node(ERE, NULL, NULL);
        now_line = line;
        n->regex = compiled(token_text.p ? token_text.p : "", token_text.n);
        advance();
        return n;
    }
    switch (token) {
    case NUM:
    case STR:
        n = node(token, NULL, NULL);
        n->value = token_value;
        advance();
        return n;
    case '(': {
        int count;
        int may_be_list = source == print_list;
        advance();
        skip_lines();
        n = list_inside(&count);
        skip_lines();
        expect(')');
        if (count > 1) {
            struct node *group = node(GROUP, n, NULL);
            if (token != IN && !(may_be_list && (token == ';' || token == NEWLINE || token == '}'
                                 || token == '>' || token == APPEND || token == '|' || token == END)))
                unexpected();
            return group;
        }
        return node(GROUP, match_record(n), NULL);
    }
    case BUILTIN:
        return builtin();
    case FUNC_NAME: {
        n = node(CALL, NULL, NULL);
        n->function = function_named(token_text.p);
        advance();
        advance();
        skip_lines();
        if (token != ')') {
            n->a = list_inside(&n->which);
            for (struct node **at = &n->a; *at; at = &(*at)->next) {
                struct node *next = (*at)->next;
                *at = match_record(*at);
                (*at)->next = next;
            }
        }
        skip_lines();
        expect(')');
        return n;
    }
    case GETLINE:
        n = node(GETLINE, NULL, NULL);
        advance();
        if (token == NAME || token == '$')
            n->a = place();
        if (token == '<') {
            advance();
            n->kind = READ_FILE;
            n->b = token == NAME || token == '$' ? place() : primary();
        }
        return n;
    case INCR:
    case DECR: {
        int kind = token;
        advance();
        struct node *p = place();
        if (p == NULL)
            unexpected();
        return node(kind, p, NULL);
    }
    default:
        n = place();
        if (n == NULL)
            unexpected();
        if (token == INCR || token == DECR) {
            n = node(token == INCR ? POST_INCR : POST_DECR, n, NULL);
            advance();
        }
        return n;
    }
}

static struct node *power(void) {
    struct node *n = primary();
    if (token != '^')
        return n;
    advance();
    struct node *right;
    if (token == '-' || token == '+' || token == '!') {
        int kind = token == '-' ? NEG : token == '+' ? PLUS : NOT;
        advance();
        right = node(kind, power(), NULL);
    } else {
        right = power();
    }
    return node('^', n, right);
}

static struct node *assignment(struct node *left);

static struct node *unary(void) {
    if (token != '-' && token != '+' && token != '!')
        return power();
    int kind = token == '-' ? NEG : token == '+' ? PLUS : NOT;
    advance();
    struct node *n = unary();
    if (kind == NOT) {
        n = match_record(n);
        if (is_place(n))
            n = assignment(n);
    }
    return node(kind, n, NULL);
}

static struct node *product(void) {
    struct node *n = unary();
    while (token == '*' || token == '/' || token == '%') {
        int kind = token;
        advance();
        n = node(kind, n, unary());
    }
    return n;
}

static struct node *sum(void) {
    struct node *n = product();
    while (token == '+' || token == '-') {
        int kind = token;
        advance();
        n = node(kind, n, product());
    }
    return n;
}

static struct node *concatenation(void) {
    struct node *n = sum();
    while (token == NUM || token == STR || token == FUNC_NAME || token == NAME || token == BUILTIN
           || token == '$' || token == '!' || token == '(' || token == INCR || token == DECR
           || token == '-' || token == '+')
        n = node(CONCAT, match_record(n), match_record(sum()));
    return n;
}

static struct node *piped(void) {
    struct node *n = concatenation();
    while (token == '|') {
        const char *p = source;
        while (*p == ' ' || *p == '\t')
            p++;
        if (strncmp(p, "getline", 7) != 0 || isalnum((unsigned char)p[7]) || p[7] == '_')
            break;
        advance();
        advance();
        n = node(READ_PIPE, NULL, n);
        if (token == NAME || token == '$')
            n->a = place();
    }
    return n;
}

static struct node *comparison(void) {
    struct node *n = piped();
    if (token == '<' || token == LE || token == EQ || token == NE || token == GE
        || (token == '>' && !no_greater)) {
        int kind = token;
        advance();
        n = node(kind, match_record(n), match_record(piped()));
    }
    return n;
}

static struct node *matching(void) {
    struct node *n = comparison();
    while (token == '~' || token == NO_MATCH) {
        int kind = token;
        advance();
        n = node(MATCH, match_record(n), comparison());
        if (kind == NO_MATCH)
            n = node(NOT, n, NULL);
    }
    return n;
}

static struct node *membership(void) {
    struct node *n = matching();
    while (token == IN && !no_in) {
        advance();
        if (token != NAME)
            unexpected();
        struct node *v = variable(token_text.p);
        advance();
        if (n->kind == GROUP)
            n = n->a;
        n = node(IN, v, match_record(n));
    }
    return n;
}

static struct node *conjunction(void) {
    struct node *n = membership();
    while (token == AND) {
        advance();
        skip_lines();
        n = node(AND, match_record(n), match_record(membership()));
    }
    return n;
}

static struct node *disjunction(void) {
    struct node *n = conjunction();
    while (token == OR) {
        advance();
        skip_lines();
        n = node(OR, match_record(n), match_record(conjunction()));
    }
    return n;
}

/* left, or what is assigned to it if that follows. */
static struct node *assignment(struct node *left) {
    static const int operators[] = { '=', 0, ADD_TO, '+', SUB_FROM, '-', MUL_BY, '*', DIV_BY, '/',
                                     MOD_BY, '%', POW_BY, '^' };
    for (int i = 0; i < 14; i += 2) {
        if (token == operators[i]) {
            advance();
            skip_lines();
            return node_which(ASSIGN, operators[i + 1], left, match_record(expression()));
        }
    }
    return left;
}

static struct node *expression(void) {
    struct node *n = disjunction();
    if (is_place(n))
        n = assignment(n);
    else if ((n->kind == MATCH || (n->kind >= OR && n->kind <= NE) || n->kind == '<' || n->kind == '>')
             && n->b && is_place(n->b))
        n->b = assignment(n->b);    /* 1 == x = 2 */
    if (token == '?') {
        advance();
        skip_lines();
        struct node *yes = match_record(expression());
        skip_lines();
        expect(':');
        skip_lines();
        struct node *c = node(COND, match_record(n), yes);
        c->c = match_record(expression());
        return c;
    }
    return n;
}

static struct node *condition(void) {
    return match_record(expression());
}

static struct node *statement(void);
static struct node *block(void);

/* What a statement ends with: ; or a new line, or a } that comes. */
static void end_statement(void) {
    if (token == ';' || token == NEWLINE)
        skip_ends();
    else if (token != '}' && token != END)
        unexpected();
}

/* The statement of a loop or a branch, on this line or the next. */
static struct node *body(void) {
    skip_lines();
    if (token == ';') {
        advance();
        skip_lines();
        return node(NOTHING, NULL, NULL);
    }
    return statement();
}

static struct node *print(void) {
    struct node *n = node(token, NULL, NULL);
    advance();
    int count = 0;
    if (token != ';' && token != NEWLINE && token != '}' && token != '>' && token != APPEND
        && token != '|' && token != END) {
        no_greater = 1;
        print_list = token == '(' ? source : NULL;
        n->a = list(&count);
        no_greater = 0;
        /* print (a, b): the list is what is in the parentheses. */
        if (count == 1 && n->a->kind == GROUP && n->a->a->next)
            n->a = n->a->a;
        for (struct node **at = &n->a; *at; at = &(*at)->next) {
            struct node *next = (*at)->next;
            *at = match_record(*at);
            (*at)->next = next;
        }
    }
    if (n->kind == PRINTF && n->a == NULL)
        unexpected();
    if (token == '>' || token == APPEND || token == '|') {
        n->which = token == APPEND ? 'a' : token;
        advance();
        no_greater = 1;
        n->b = concatenation();
        no_greater = 0;
    }
    return n;
}

/* for (NAME in NAME), whose tokens are looked at before they are taken. */
static struct node *each(void) {
    const char *at = source;
    int from = line;
    int t = token;
    char *name = token == NAME ? strdup(token_text.p) : NULL;
    if (name) {
        advance();
        if (token == IN) {
            advance();
            if (token == NAME) {
                struct node *array = variable(token_text.p);
                advance();
                if (token == ')') {
                    advance();
                    struct node *n = node(FOR_IN, variable(name), array);
                    free(name);
                    return n;
                }
            }
        }
        source = at;
        line = from;
        token = t;
        token_text.n = 0;
        add(&token_text, name, (int)strlen(name) + 1);
        free(name);
    }
    return NULL;
}

static struct node *simple(void) {
    if (token == PRINT || token == PRINTF)
        return print();
    if (token == DELETE) {
        advance();
        if (token != NAME)
            unexpected();
        struct node *p = place();
        if (p->kind == ELEMENT) {
            p->kind = DELETE;
            return p;
        }
        return node(DELETE_ALL, p, NULL);
    }
    return node(EXPR, condition(), NULL);
}

static struct node *statement(void) {
    struct node *n;
    int kind = token;
    switch (kind) {
    case '{':
        n = block();
        if (token == ';' || token == NEWLINE)
            skip_ends();
        return n;
    case IF:
        advance();
        expect('(');
        n = node(IF, condition(), NULL);
        expect(')');
        n->b = body();
        if (token == ELSE) {
            advance();
            n->c = body();
        }
        return n;
    case WHILE:
        advance();
        expect('(');
        n = node(WHILE, condition(), NULL);
        expect(')');
        loops++;
        n->b = body();
        loops--;
        skip_ends();
        return n;
    case DO:
        advance();
        n = node(DO, NULL, NULL);
        loops++;
        n->b = body();
        loops--;
        if (token != WHILE)
            unexpected();
        advance();
        expect('(');
        n->a = condition();
        expect(')');
        break;
    case FOR:
        advance();
        expect('(');
        n = each();
        if (n == NULL) {
            n = node(FOR, NULL, NULL);
            if (token != ';')
                n->a = simple();
            expect(';');
            skip_lines();
            if (token != ';')
                n->b = condition();
            expect(';');
            skip_lines();
            if (token != ')')
                n->c = simple();
            expect(')');
        }
        loops++;
        n->d = body();
        loops--;
        skip_ends();
        return n;
    case BREAK:
    case CONTINUE:
        if (loops == 0)
            wrong("break and continue are for loops");
        /* fall through */
    case NEXT:
    case NEXT_FILE:
        advance();
        n = node(kind, NULL, NULL);
        break;
    case EXIT:
    case RETURN:
        if (kind == RETURN && !in_function)
            wrong("return is for functions");
        advance();
        n = node(kind, NULL, NULL);
        if (token != ';' && token != NEWLINE && token != '}' && token != END)
            n->a = condition();
        break;
    default:
        n = simple();
    }
    end_statement();
    return n;
}

static struct node *block(void) {
    struct node *first = NULL;
    struct node **end = &first;
    int in = no_in, greater = no_greater;
    no_in = no_greater = 0;
    expect('{');
    skip_ends();
    while (token != '}') {
        *end = statement();
        end = &(*end)->next;
        skip_ends();
    }
    advance();
    no_in = in;
    no_greater = greater;
    return node(BLOCK, first, NULL);
}

static void read_function(void) {
    advance();
    if (token != NAME && token != FUNC_NAME)
        unexpected();
    struct function *f = function_named(token_text.p);
    if (f->defined)
        wrong("a function has two bodies");
    f->defined = 1;
    advance();
    expect('(');
    while (token == NAME) {
        parameters = grow(parameters, (size_t)(parameter_count + 1) * sizeof *parameters);
        parameters[parameter_count++] = strdup(token_text.p);
        advance();
        if (token != ',')
            break;
        advance();
        skip_lines();
    }
    expect(')');
    skip_lines();
    f->parameters = parameter_count;
    in_function = 1;
    f->body = block();
    in_function = 0;
    while (parameter_count > 0)
        free(parameters[--parameter_count]);
}

static void read_program(void) {
    struct rule **begin_end = &begins, **rule_end = &rules, **end_end = &ends;
    advance();
    skip_ends();
    while (token != END) {
        if (token == FUNCTION) {
            read_function();
            skip_ends();
            continue;
        }
        struct rule *r = get(sizeof *r);
        struct rule ***where = &rule_end;
        if (token == BEGIN_WORD || token == END_WORD) {
            where = token == BEGIN_WORD ? &begin_end : &end_end;
            advance();
            if (token != '{')
                unexpected();
        } else if (token != '{') {
            r->pattern = condition();
            if (token == ',') {
                advance();
                skip_lines();
                r->end = condition();
            }
        }
        if (token == '{')
            r->action = block();
        else if (token != NEWLINE && token != ';' && token != END)
            unexpected();
        **where = r;
        *where = &r->next;
        skip_ends();
    }
    for (struct function *f = functions; f; f = f->next) {
        now_line = f->line;
        if (!f->defined)
            fail("there is no function %s", f->name);
    }
}

/* Running it */

enum { GO_ON, BROKE, CONTINUES, RETURNED };

static jmp_buf to_next, to_exit;
static int may_next;                /* a record is being looked at */
static int next_file;
static int exit_status;
static struct cell returned;

static void eval(const struct node *n, struct cell *out);

static void take_as(struct cell *v, const struct node *n) {
    eval(n, v);
}

static double number(const struct node *n) {
    struct cell v;
    if (n->kind == NUM)
        return n->value.n;
    if (n->kind == LOCAL || n->kind == GLOBAL)
        return to_number(scalar_of(n));
    take_as(&v, n);
    double d = to_number(&v);
    clear(&v);
    return d;
}

static struct str *string(const struct node *n) {
    struct cell v;
    take_as(&v, n);
    struct str *s = to_string(&v);
    clear(&v);
    return s;
}

static int holds(const struct node *n) {
    struct cell v;
    take_as(&v, n);
    int yes = is_true(&v);
    clear(&v);
    return yes;
}

/* What indexes an element: more than one, with SUBSEP between them. */
static struct str *index_of(const struct node *n) {
    if (n->next == NULL)
        return string(n);
    struct text t = { 0 };
    struct str *between = special_string(V_SUBSEP);
    for (const struct node *i = n; i; i = i->next) {
        struct str *s = string(i);
        if (i != n)
            add(&t, between->s, between->length);
        add(&t, s->s, s->length);
        drop(s);
    }
    drop(between);
    return taken(&t);
}

static void set_special(int which, const struct cell *v) {
    if (which == V_NF) {
        set_field_count((int)to_number(v));
        return;
    }
    set_scalar(&globals[which]->slot, v);
    if (which == V_CONVFMT || which == V_OFMT) {
        struct cell *c = special(which);
        struct str *s = to_string(c);
        clear(c);
        set_string(c, s, 0);
    }
}

static void assign(const struct node *place, const struct cell *v) {
    switch (place->kind) {
    case SPECIAL:
        if (globals[place->which]->slot.kind == ARRAY)
            fail("%s is an array", globals[place->which]->name);
        set_special(place->which, v);
        return;
    case FIELD: {
        double which = number(place->a);
        struct str *s;
        if (which == 0) {
            s = to_string(v);
            set_record(s);
            return;
        }
        struct cell *f = field(which);
        if (f == NULL) {
            set_field_count((int)which);
            f = &fields[(int)which];
        }
        struct cell old = *f;
        copy(f, v);
        clear(&old);
        is_joined = 0;
        return;
    }
    case ELEMENT: {
        struct str *key = index_of(place->b);
        struct cell *e = element(array_of(place->a), key);
        struct cell old = *e;
        copy(e, v);
        clear(&old);
        drop(key);
        return;
    }
    default: {
        struct cell *c = scalar_of(place);
        struct cell old = *c;
        copy(c, v);
        clear(&old);
    }
    }
}

static double compute(int operator, double x, double y) {
    switch (operator) {
    case '+': return x + y;
    case '-': return x - y;
    case '*': return x * y;
    case '/':
        if (y == 0)
            fail("division by zero");
        return x / y;
    case '%':
        if (y == 0)
            fail("division by zero");
        return fmod(x, y);
    default:
        if (y >= 0 && y <= 1024 && y == (int)y) {
            double p = 1;           /* exact while it fits */
            for (int k = (int)y; k > 0; k >>= 1) {
                if (k & 1)
                    p *= x;
                if (k > 1)
                    x *= x;
            }
            return p;
        }
        return pow(x, y);
    }
}

static int compare(const struct node *n) {
    struct cell x, y;
    int order;
    take_as(&x, n->a);
    take_as(&y, n->b);
    look(&x);
    look(&y);
    if ((x.is & NUMBER) && (y.is & NUMBER)) {
        /* A NaN is not like anything. */
        order = x.n < y.n ? -1 : x.n > y.n ? 1 : x.n == y.n ? 0 : 2;
    } else {
        struct str *s = to_string(&x);
        struct str *t = to_string(&y);
        int most = s->length < t->length ? s->length : t->length;
        order = memcmp(s->s, t->s, (size_t)most);
        if (order == 0)
            order = s->length - t->length;
        order = order < 0 ? -1 : order > 0;
        drop(s);
        drop(t);
    }
    clear(&x);
    clear(&y);
    switch (n->kind) {
    case '<': return order == -1;
    case LE: return order == -1 || order == 0;
    case EQ: return order == 0;
    case NE: return order != 0;
    case '>': return order == 1;
    default: return order == 1 || order == 0;
    }
}

/* The expression that n is, or that its string holds. */
static const struct regex *regex_of(const struct node *n) {
    if (n->kind == ERE)
        return n->regex;
    struct str *s = string(n);
    const struct regex *r = compiled(s->s, s->length);
    drop(s);
    return r;
}

static int matches(const struct node *n) {
    struct str *s;
    if (n->a) {
        s = string(n->a);
    } else {
        join_record();
        s = to_string(&record);
    }
    int yes = finds(regex_of(n->b), s->s);
    drop(s);
    return yes;
}

/* Writes the arguments of n, the first of which is the format, into t. */
static void format(struct text *t, const struct node *n) {
    struct str *f = string(n);
    const char *p = f->s;
    const char *end = p + f->length;
    n = n->next;
    while (p < end) {
        if (*p != '%') {
            const char *from = p;
            while (p < end && *p != '%')
                p++;
            add(t, from, (int)(p - from));
            continue;
        }
        if (p + 1 < end && p[1] == '%') {
            add_octet(t, '%');
            p += 2;
            continue;
        }
        const char *from = p++;
        char flags[8];
        int flag_count = 0;
        int left = 0;
        while (p < end && *p && strchr("-+ #0", *p)) {
            left = left || *p == '-';
            if (flag_count < 6)
                flags[flag_count++] = *p;
            p++;
        }
        int size[2] = { 0, -1 };
        for (int k = 0; k < 2; k++) {
            if (k == 1) {
                if (p == end || *p != '.')
                    break;
                p++;
                size[1] = 0;
            }
            if (p < end && *p == '*') {
                p++;
                size[k] = n ? (int)number(n) : 0;
                n = n ? n->next : NULL;
                if (k == 0 && size[0] < 0) {
                    left = 1;
                    flags[flag_count++] = '-';
                    size[0] = -size[0];
                }
            } else {
                while (p < end && isdigit((unsigned char)*p))
                    size[k] = size[k] * 10 + (*p++ - '0');
            }
        }
        while (p < end && *p && strchr("hlLqjzt", *p))
            p++;
        int c = p < end ? *p++ : 0;
        if (c == 0 || !strchr("diouxXcseEfFgGaA", c)) {
            add(t, from, (int)(p - from));
            continue;
        }
        if (n == NULL)
            fail("printf has too few arguments for its format");
        struct cell v;
        take_as(&v, n);
        n = n->next;
        if (c == 'c' || c == 's') {
            struct str *s;
            look(&v);
            if (c == 'c' && (v.is & NUMBER) && (!(v.is & STRING) || (v.is & LOOKS))) {
                char one[4];
                s = str_of(one, v.n >= 0 && v.n < 0x110000 ? utf8_put(one, (int)v.n) : 0);
            } else {
                s = to_string(&v);
            }
            int octets = s->length;
            if (c == 'c' && octets > 0)
                octets = utf8_after(s->s, octets, 0);
            else if (c == 's' && size[1] >= 0)
                octets = utf8_offset(s->s, octets, size[1]);
            /* The width is in characters, as length() counts. */
            int blanks = size[0] - (size[0] > 0 ? utf8_count(s->s, octets) : 0);
            for (int k = 0; !left && k < blanks; k++)
                add_octet(t, ' ');
            add(t, s->s, octets);
            for (int k = 0; left && k < blanks; k++)
                add_octet(t, ' ');
            drop(s);
        } else {
            char spec[24];
            double d = to_number(&v);
            int whole = strchr("diouxX", c) != NULL;
            int fits = d - d == 0 && d < 9.2e18 && d > -9.2e18;
            flags[flag_count] = 0;
            if (whole && (!fits || (c != 'd' && c != 'i' && d < 0))) {
                c = 'f';            /* more than a long holds, or no number */
                whole = 0;
                size[1] = 0;
                d = trunc(d);
            }
            snprintf(spec, sizeof spec, "%%%s*%s%s%c", flags, size[1] >= 0 ? ".*" : "",
                     whole ? "ll" : "", c);
            for (int most = 100;; most *= 4) {
                int wrote;
                need(t, most);
                if (whole && size[1] >= 0)
                    wrote = snprintf(t->p + t->n, (size_t)most, spec, size[0], size[1], (long long)d);
                else if (whole)
                    wrote = snprintf(t->p + t->n, (size_t)most, spec, size[0], (long long)d);
                else if (size[1] >= 0)
                    wrote = snprintf(t->p + t->n, (size_t)most, spec, size[0], size[1], d);
                else
                    wrote = snprintf(t->p + t->n, (size_t)most, spec, size[0], d);
                if (wrote < most) {
                    t->n += wrote > 0 ? wrote : 0;
                    break;
                }
            }
        }
        clear(&v);
    }
    drop(f);
}

/* sub, or gsub if all: how many changes were made. */
static int substitute(const struct node *arguments, int all) {
    static const struct node whole = { .kind = NUM };
    static const struct node of_record = { .kind = FIELD, .a = (struct node *)&whole };
    const struct regex *r = regex_of(arguments);
    struct str *with = string(arguments->next);
    const struct node *target = arguments->next->next ? arguments->next->next : &of_record;
    struct str *s = string(target);
    struct text t = { 0 };
    int count = 0;
    int at = 0;                     /* what is before it has been written */
    int from = 0;
    int ended = -1;                 /* where the last match did */
    regmatch_t m[1];
    while (from <= s->length
           && regexec(&r->compiled, s->s + from, 1, m, from > 0 ? REG_NOTBOL : 0) == 0) {
        int start = from + (int)m[0].rm_so;
        int end = from + (int)m[0].rm_eo;
        if (start != end || start != ended) {
            count++;
            add(&t, s->s + at, start - at);
            for (int i = 0; i < with->length; i++) {
                int c = with->s[i];
                if (c == '\\' && i + 1 < with->length && (with->s[i + 1] == '&' || with->s[i + 1] == '\\'))
                    add_octet(&t, with->s[++i]);
                else if (c == '&')
                    add(&t, s->s + start, end - start);
                else
                    add_octet(&t, c);
            }
            at = end;
            if (!all)
                break;
        }
        ended = end;
        from = end;
        if (start == end)
            from = end < s->length ? utf8_after(s->s, s->length, end) : end + 1;
    }
    if (count > 0) {
        struct cell v;
        add(&t, s->s + at, s->length - at);
        set_string(&v, taken(&t), 0);
        assign(target, &v);
        clear(&v);
    }
    drop(s);
    drop(with);
    return count;
}

static struct array *parts;

static void add_part(const char *p, int n) {
    char digits[16];
    struct str *key = str_of(digits, snprintf(digits, sizeof digits, "%d", parts->count + 1));
    struct cell *e = element(parts, key);
    clear(e);
    set_string(e, str_of(p, n), UNKNOWN);
    drop(key);
}

/* rand() of C has too few values: two of these make one of awk's. */
static long long chance = 1;

static double next_chance(void) {
    long long high = chance * 48271 % 2147483647;
    chance = high * 48271 % 2147483647;
    return ((double)(high - 1) + (double)(chance - 1) / 2147483646.0) / 2147483646.0;
}

static double seed;

static void call_builtin(const struct node *n, struct cell *out) {
    const struct node *a = n->a;
    const struct node *b = a ? a->next : NULL;
    double result = 0;
    switch (n->which) {
    case ATAN2: {
        double y = number(a);
        result = atan2(y, number(b));
        break;
    }
    case COS: result = cos(number(a)); break;
    case EXP: result = exp(number(a)); break;
    case INT: result = trunc(number(a)); break;
    case LOG: result = log(number(a)); break;
    case SIN: result = sin(number(a)); break;
    case SQRT: result = sqrt(number(a)); break;
    case RAND: result = next_chance(); break;
    case SRAND: {
        double next = a ? number(a) : (double)time(NULL);
        result = seed;
        seed = next;
        chance = (long long)fmod(fabs(next), 2147483646.0) + 1;
        next_chance();
        break;
    }
    case CLOSE: {
        struct str *name = string(a);
        result = -1;
        struct stream *next;
        for (struct stream *s = streams; s; s = next) {
            next = s->next;
            if (s != input && s->name->length == name->length
                && memcmp(s->name->s, name->s, (size_t)name->length) == 0)
                result = close_stream(s);
        }
        drop(name);
        break;
    }
    case FFLUSH:
        if (a)
            clear((take_as(out, a), out));
        flush_all();
        break;
    case SYSTEM: {
        struct str *s = string(a);
        flush_all();
        result = status_of(system(s->s));
        drop(s);
        break;
    }
    case INDEX: {
        struct str *s = string(a);
        struct str *t = string(b);
        const char *found = NULL;
        if (t->length <= s->length)
            found = memmem(s->s, (size_t)s->length, t->s, (size_t)t->length);
        result = found ? utf8_count(s->s, (int)(found - s->s)) + 1 : 0;
        drop(s);
        drop(t);
        break;
    }
    case LENGTH: {
        if (a && (a->kind == GLOBAL || a->kind == LOCAL) && slot_of(a)->kind == ARRAY) {
            result = slot_of(a)->array->count;
            break;
        }
        struct str *s;
        if (a) {
            s = string(a);
        } else {
            join_record();
            s = to_string(&record);
        }
        result = utf8_count(s->s, s->length);
        drop(s);
        break;
    }
    case SUBSTR: {
        struct str *s = string(a);
        /* The characters from round(m) up to round(m) + round(n), not included. */
        double from = rint(number(b));
        double to = b->next ? from + rint(number(b->next)) : HUGE_VAL;
        int length = s->length;
        if (from < 1 || from != from)
            from = 1;
        if (to != to || to <= from || from > length) {
            set_string(out, str_of("", 0), 0);
        } else {
            int start = utf8_offset(s->s, length, (int)from - 1);
            int rest = length - start;
            int most = to - from < rest ? utf8_offset(s->s + start, rest, (int)(to - from)) : rest;
            set_string(out, str_of(s->s + start, most), 0);
        }
        drop(s);
        return;
    }
    case MATCH_AT: {
        struct str *s = string(a);
        regmatch_t m[1];
        double length = -1;
        if (regexec(&regex_of(b)->compiled, s->s, 1, m, 0) == 0) {
            result = utf8_count(s->s, (int)m[0].rm_so) + 1;
            length = utf8_count(s->s + m[0].rm_so, (int)(m[0].rm_eo - m[0].rm_so));
        }
        clear(special(V_RSTART));
        set_number(special(V_RSTART), result);
        clear(special(V_RLENGTH));
        set_number(special(V_RLENGTH), length);
        drop(s);
        break;
    }
    case SPLIT: {
        struct str *s = string(a);
        const struct node *by = b->next;
        const struct regex *r = by && by->kind == ERE ? by->regex : NULL;
        struct str *separator = r ? str_of("", 0) : by ? string(by) : special_string(V_FS);
        parts = array_of(b);
        remove_all(parts);
        divide(s->s, s->length, separator, r, 0, add_part);
        result = parts->count;
        drop(separator);
        drop(s);
        break;
    }
    case SUB: result = substitute(a, 0); break;
    case GSUB: result = substitute(a, 1); break;
    case SPRINTF: {
        struct text t = { 0 };
        format(&t, a);
        set_string(out, taken(&t), 0);
        return;
    }
    default: {
        struct str *s = string(a);
        struct text t = { 0 };
        for (int i = 0; i < s->length;) {
            int c = (unsigned char)s->s[i];
            char one[4];
            i += c < 128 ? 1 : utf8_get(s->s + i, s->length - i, &c);
            c = (int)(n->which == TO_LOWER ? towlower((wint_t)c) : towupper((wint_t)c));
            add(&t, one, utf8_put(one, c));
        }
        set_string(out, taken(&t), 0);
        drop(s);
        return;
    }
    }
    set_number(out, result);
}

static int run(const struct node *n);

static void call(const struct node *n, struct cell *out) {
    struct function *f = n->function;
    if (n->which > f->parameters)
        fail("%s gets %d arguments", f->name, n->which);
    if (++depth > 1000)
        fail("%s calls itself too often", f->name);
    struct slot *slots = get((size_t)f->parameters * sizeof *slots);
    int i = 0;
    for (const struct node *a = n->a; a; a = a->next, i++) {
        if (a->kind == LOCAL || a->kind == GLOBAL) {
            struct slot *s = slot_of(a);
            if (s->kind == ARRAY) {
                slots[i] = *s;
                continue;
            }
            if (s->kind == UNSET) {
                slots[i].given = s;
                continue;
            }
        }
        slots[i].kind = SCALAR;
        take_as(&slots[i].cell, a);
    }
    int given = i;
    struct slot *before = frame;
    int at = now_line;
    frame = slots;
    copy(&returned, &unset);
    run(f->body);
    *out = returned;
    frame = before;
    now_line = at;
    depth--;
    for (i = 0; i < f->parameters; i++) {
        if (slots[i].kind == SCALAR)
            clear(&slots[i].cell);
        /* An array of its own, and not one that it was given. */
        if (slots[i].kind == ARRAY && i >= given) {
            remove_all(slots[i].array);
            free(slots[i].array->rows);
            free(slots[i].array);
        }
    }
    free(slots);
}

static void read_line(const struct node *n, struct cell *out) {
    struct str *s;
    if (n->kind == GETLINE) {
        s = next_record();
    } else {
        struct str *name = string(n->b);
        struct stream *from = stream_of(name, n->kind == READ_FILE ? '<' : '-');
        drop(name);
        if (from == NULL) {
            set_number(out, -1);
            return;
        }
        s = read_record(from);
    }
    if (s) {
        if (n->kind != READ_FILE)
            count_up(V_NR);
        if (n->kind == GETLINE)
            count_up(V_FNR);
        if (n->a) {
            struct cell v;
            set_string(&v, s, UNKNOWN);
            assign(n->a, &v);
            clear(&v);
        } else {
            set_record(s);
        }
    }
    set_number(out, s != NULL);
}

/* The value of n in *out, which the caller clears. */
static void eval(const struct node *n, struct cell *out) {
    switch (n->kind) {
    case NUM:
    case STR:
        copy(out, &n->value);
        return;
    case GROUP:
        eval(n->a, out);
        if (out->is & UNKNOWN)
            look(out);
        return;
    case GLOBAL:
    case LOCAL:
        copy(out, scalar_of(n));
        return;
    case SPECIAL:
        if (n->which == V_NF)
            split_record();
        if (globals[n->which]->slot.kind == ARRAY)
            fail("%s is an array", globals[n->which]->name);
        copy(out, special(n->which));
        return;
    case FIELD: {
        const struct cell *f = field(number(n->a));
        copy(out, f ? f : &unset);
        return;
    }
    case ELEMENT: {
        struct str *key = index_of(n->b);
        copy(out, element(array_of(n->a), key));
        drop(key);
        return;
    }
    case ASSIGN:
        if (n->which == 0) {
            eval(n->b, out);
        } else {
            double y = number(n->b);
            set_number(out, compute(n->which, number(n->a), y));
        }
        assign(n->a, out);
        return;
    case INCR:
    case DECR:
    case POST_INCR:
    case POST_DECR: {
        double old = number(n->a);
        double now = n->kind == INCR || n->kind == POST_INCR ? old + 1 : old - 1;
        set_number(out, now);
        assign(n->a, out);
        if (n->kind == POST_INCR || n->kind == POST_DECR)
            set_number(out, old);
        return;
    }
    case COND:
        eval(holds(n->a) ? n->b : n->c, out);
        return;
    case AND: set_number(out, holds(n->a) && holds(n->b)); return;
    case OR: set_number(out, holds(n->a) || holds(n->b)); return;
    case NOT: set_number(out, !holds(n->a)); return;
    case NEG: set_number(out, -number(n->a)); return;
    case PLUS: set_number(out, number(n->a)); return;
    case MATCH: set_number(out, matches(n)); return;
    case ERE:
        join_record();
        set_number(out, finds(n->regex, record.s->s));
        return;
    case IN: {
        struct str *key = index_of(n->b);
        set_number(out, *place_of(array_of(n->a), key, hash_of(key)) != NULL);
        drop(key);
        return;
    }
    case '<':
    case '>':
    case LE:
    case GE:
    case EQ:
    case NE:
        set_number(out, compare(n));
        return;
    case CONCAT: {
        struct str *x = string(n->a);
        struct str *y = string(n->b);
        struct str *both = room_for(x->length + y->length);
        memcpy(both->s, x->s, (size_t)x->length);
        memcpy(both->s + x->length, y->s, (size_t)y->length);
        drop(x);
        drop(y);
        set_string(out, both, 0);
        return;
    }
    case BUILTIN: call_builtin(n, out); return;
    case CALL: call(n, out); return;
    case GETLINE:
    case READ_FILE:
    case READ_PIPE:
        read_line(n, out);
        return;
    default: {
        double x = number(n->a);
        set_number(out, compute(n->kind, x, number(n->b)));
    }
    }
}

static void write_out(const struct node *n) {
    struct text t = { 0 };
    if (n->kind == PRINTF) {
        format(&t, n->a);
    } else {
        struct str *s;
        if (n->a == NULL) {
            join_record();
            add(&t, record.s->s, record.s->length);
        }
        for (const struct node *a = n->a; a; a = a->next) {
            struct cell v;
            take_as(&v, a);
            s = v.is & STRING ? keep(v.s) : from_number(v.n, V_OFMT);
            add(&t, s->s, s->length);
            drop(s);
            clear(&v);
            if (a->next) {
                s = special_string(V_OFS);
                add(&t, s->s, s->length);
                drop(s);
            }
        }
        s = special_string(V_ORS);
        add(&t, s->s, s->length);
        drop(s);
    }
    FILE *f = stdout;
    if (n->b) {
        struct str *name = string(n->b);
        f = stream_of(name, n->which)->f;
        drop(name);
    }
    if (t.n > 0 && fwrite(t.p, 1, (size_t)t.n, f) != (size_t)t.n)
        fail("cannot write: %s", strerror(errno));
    free(t.p);
}

/* The elements may change while they are gone through: the names are taken
   before, and those that are gone by then are left out. */
static int run_each(const struct node *n) {
    struct array *a = array_of(n->b);
    int count = a->count;
    struct str **names = get((size_t)count * sizeof *names);
    int k = 0;
    int how = GO_ON;
    for (int i = 0; i < a->size; i++) {
        for (struct entry *e = a->rows[i]; e; e = e->next)
            names[k++] = keep(e->key);
    }
    for (k = 0; k < count; k++) {
        if (how != BROKE && how != RETURNED && *place_of(a, names[k], hash_of(names[k]))) {
            struct cell v;
            set_string(&v, keep(names[k]), UNKNOWN);
            assign(n->a, &v);
            clear(&v);
            how = run(n->d);
        }
        drop(names[k]);
    }
    free(names);
    return how == RETURNED ? RETURNED : GO_ON;
}

static int run(const struct node *n) {
    int how;
    now_line = n->line;
    switch (n->kind) {
    case BLOCK:
        for (const struct node *s = n->a; s; s = s->next) {
            how = run(s);
            if (how != GO_ON)
                return how;
        }
        return GO_ON;
    case EXPR: {
        struct cell v;
        take_as(&v, n->a);
        clear(&v);
        return GO_ON;
    }
    case PRINT:
    case PRINTF:
        write_out(n);
        return GO_ON;
    case IF:
        return holds(n->a) ? run(n->b) : n->c ? run(n->c) : GO_ON;
    case WHILE:
        while (holds(n->a)) {
            how = run(n->b);
            if (how == RETURNED)
                return how;
            if (how == BROKE)
                break;
        }
        return GO_ON;
    case DO:
        do {
            how = run(n->b);
            if (how == RETURNED)
                return how;
            if (how == BROKE)
                break;
        } while (holds(n->a));
        return GO_ON;
    case FOR:
        if (n->a)
            run(n->a);
        while (n->b == NULL || holds(n->b)) {
            how = run(n->d);
            if (how == RETURNED)
                return how;
            if (how == BROKE)
                break;
            if (n->c)
                run(n->c);
        }
        return GO_ON;
    case FOR_IN:
        return run_each(n);
    case BREAK:
        return BROKE;
    case CONTINUE:
        return CONTINUES;
    case NEXT:
    case NEXT_FILE:
        if (!may_next)
            fail("next is for records, and not for BEGIN or END");
        next_file = n->kind == NEXT_FILE;
        longjmp(to_next, 1);
    case EXIT:
        if (n->a)
            exit_status = (int)number(n->a);
        longjmp(to_exit, 1);
    case RETURN:
        if (n->a) {
            struct cell v;
            take_as(&v, n->a);
            clear(&returned);
            returned = v;
        }
        return RETURNED;
    case DELETE: {
        struct str *key = index_of(n->b);
        remove_from(array_of(n->a), key);
        drop(key);
        return GO_ON;
    }
    case DELETE_ALL:
        remove_all(array_of(n->a));
        return GO_ON;
    default:
        return GO_ON;
    }
}

static void run_rules(void) {
    for (struct rule *r = rules; r; r = r->next) {
        if (r->pattern && !r->inside) {
            now_line = r->pattern->line;
            if (!holds(r->pattern))
                continue;
            r->inside = r->end != NULL;
        }
        if (r->inside && holds(r->end))
            r->inside = 0;
        if (r->action) {
            run(r->action);
        } else {
            static const struct node plain = { .kind = PRINT };
            write_out(&plain);
        }
    }
}

static void run_all(void) {
    struct slot *top = frame;
    if (setjmp(to_exit) == 0) {
        for (struct rule *r = begins; r; r = r->next)
            run(r->action);
        if (rules || ends) {
            if (setjmp(to_next) != 0) {
                /* What a function that was left behind had is lost. */
                frame = top;
                depth = 0;
                if (next_file) {
                    next_file = 0;
                    if (input == NULL || !next_input())
                        goto over;
                }
            }
            may_next = 1;
            struct str *s;
            while ((s = next_record()) != NULL) {
                count_up(V_NR);
                count_up(V_FNR);
                set_record(s);
                run_rules();
            }
        }
    over:
        may_next = 0;
    } else {
        /* exit in BEGIN or in a rule goes on with END. */
        may_next = 0;
    }
    frame = top;
    depth = 0;
    if (setjmp(to_exit) == 0) {
        for (const struct rule *r = ends; r; r = r->next)
            run(r->action);
    }
}

static void set_element(struct array *a, const char *key, const char *value) {
    struct str *k = str_of(key, (int)strlen(key));
    struct cell *e = element(a, k);
    clear(e);
    set_string(e, str_of(value, (int)strlen(value)), UNKNOWN);
    drop(k);
}

static void set_up(void) {
    empty = room_for(0);
    unset.s = keep(empty);
    for (int i = 0; i < SPECIALS; i++) {
        int at = global_named(special_names[i]);
        struct slot *s = &globals[at]->slot;
        s->kind = SCALAR;
        set_string(&s->cell, str_of("", 0), 0);
    }
    static const struct {
        int which;
        const char *text;
    } first[] = {
        { V_CONVFMT, "%.6g" }, { V_OFMT, "%.6g" }, { V_FS, " " }, { V_OFS, " " }, { V_ORS, "\n" },
        { V_RS, "\n" }, { V_SUBSEP, "\034" },
    };
    for (int i = 0; i < (int)(sizeof first / sizeof first[0]); i++) {
        clear(special(first[i].which));
        set_string(special(first[i].which), str_of(first[i].text, (int)strlen(first[i].text)), 0);
    }
    static const int numbers[] = { V_FNR, V_NF, V_NR, V_RSTART };
    for (int i = 0; i < 4; i++) {
        clear(special(numbers[i]));
        set_number(special(numbers[i]), 0);
    }
    clear(special(V_RLENGTH));
    set_number(special(V_RLENGTH), -1);
    struct slot *s = &globals[V_ENVIRON]->slot;
    clear(&s->cell);
    s->kind = ARRAY;
    s->array = new_array();
    for (char **e = environ; e && *e; e++) {
        char *equals = strchr(*e, '=');
        if (equals) {
            char *name = strndup(*e, (size_t)(equals - *e));
            set_element(s->array, name, equals + 1);
            free(name);
        }
    }
    s = &globals[V_ARGV]->slot;
    clear(&s->cell);
    s->kind = ARRAY;
    s->array = new_array();
    set_string(&record, str_of("", 0), UNKNOWN);
}

static void read_source(struct text *t, const char *path) {
    int from_input = strcmp(path, "-") == 0;
    FILE *f = from_input ? stdin : fopen(path, "r");
    if (f == NULL)
        fail("%s: %s", path, strerror(errno));
    char buf[512];
    size_t n;
    while ((n = fread(buf, 1, sizeof buf, f)) > 0)
        add(t, buf, (int)n);
    add_octet(t, '\n');
    if (!from_input)
        fclose(f);
}

static int usage(void) {
    fprintf(stderr, "usage: awk [-F SEPARATOR] [-v NAME=VALUE]... (PROGRAM | -f FILE...) [FILE | NAME=VALUE]...\n");
    return 2;
}

int main(int argc, char **argv) {
    set_up();
    struct text program = { 0 };
    const char *separator = NULL;
    const char **values = get((size_t)argc * sizeof *values);
    int value_count = 0;
    int c;
    while ((c = getopt(argc, argv, "+F:f:v:")) != -1) {
        switch (c) {
        case 'F': separator = optarg; break;
        case 'f': read_source(&program, optarg); break;
        case 'v': values[value_count++] = optarg; break;
        default: return usage();
        }
    }
    if (program.n == 0) {
        if (optind == argc)
            return usage();
        add(&program, argv[optind], (int)strlen(argv[optind]));
        optind++;
    }
    add_octet(&program, 0);
    source = program.p;
    read_program();
    now_line = 0;
    struct cell v;
    if (separator) {
        set_string(&v, unescaped(separator, (int)strlen(separator)), 0);
        set_special(V_FS, &v);
        clear(&v);
    }
    for (int i = 0; i < value_count; i++) {
        if (!assign_operand(values[i]))
            fail("not NAME=VALUE: %s", values[i]);
    }
    struct array *arguments = globals[V_ARGV]->slot.array;
    set_element(arguments, "0", "awk");
    for (int i = optind; i < argc; i++) {
        char key[16];
        snprintf(key, sizeof key, "%d", i - optind + 1);
        set_element(arguments, key, argv[i]);
    }
    clear(special(V_ARGC));
    set_number(special(V_ARGC), argc - optind + 1);
    record_separator = special_string(V_FS);
    run_all();
    close_all();
    return exit_status & 255;
}
