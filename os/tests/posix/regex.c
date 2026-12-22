/* regex.c: regular expressions, patterns of files and the rest of <string.h>
   (ADR-0092). It runs on the host too, and regex.out is what it writes there:
       cc -D_GNU_SOURCE -o /tmp/regex regex.c && /tmp/regex > regex.out
   but for the lines of (a|ab)(c|bcd)(d*), where glibc does not give the first
   part the longest match that POSIX asks for. */
#include <fnmatch.h>
#include <libgen.h>
#include <regex.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>

/* Compiles and runs one expression; flags are letters: e extended, i no case,
   n lines, s no parts, b not the beginning of a line, f not the end. */
static void match(const char *flags, const char *pattern, const char *text) {
    int c = 0, e = 0;
    c |= strchr(flags, 'e') ? REG_EXTENDED : 0;
    c |= strchr(flags, 'i') ? REG_ICASE : 0;
    c |= strchr(flags, 'n') ? REG_NEWLINE : 0;
    c |= strchr(flags, 's') ? REG_NOSUB : 0;
    e |= strchr(flags, 'b') ? REG_NOTBOL : 0;
    e |= strchr(flags, 'f') ? REG_NOTEOL : 0;
    regex_t re;
    printf("%s /%s/", flags, pattern);
    int err = regcomp(&re, pattern, c);
    if (err != 0) {
        const char *name = err == REG_BADPAT ? "BADPAT" : err == REG_ECOLLATE ? "ECOLLATE"
            : err == REG_ECTYPE ? "ECTYPE" : err == REG_EESCAPE ? "EESCAPE" : err == REG_ESUBREG ? "ESUBREG"
            : err == REG_EBRACK ? "EBRACK" : err == REG_EPAREN ? "EPAREN" : err == REG_EBRACE ? "EBRACE"
            : err == REG_BADBR ? "BADBR" : err == REG_ERANGE ? "ERANGE" : err == REG_BADRPT ? "BADRPT" : "?";
        printf(" %s\n", name);
        return;
    }
    regmatch_t m[10];
    err = regexec(&re, text, c & REG_NOSUB ? 0 : 10, m, e);
    printf(" '%s' %d:%s", text, (int)re.re_nsub, err == 0 ? "" : err == REG_NOMATCH ? " no" : " error");
    for (int i = 0; err == 0 && !(c & REG_NOSUB) && i <= (int)re.re_nsub; i++)
        printf(" (%d,%d)", (int)m[i].rm_so, (int)m[i].rm_eo);
    printf("\n");
    regfree(&re);
}

static void expressions(void) {
    match("", "abc", "xabcy");
    match("", "a*", "baa");
    match("", "*a", "b*a");
    match("", "\\(*a\\)", "b*a");
    match("", "a\\{2,3\\}", "aaaa");
    match("", "a\\{2", "aaaa");
    match("", "a\\{3,2\\}", "aaaa");
    match("", "a{2}", "a{2}");
    match("", "a|b", "a|b");
    match("", "\\(a\\)\\(b\\)*", "abab");
    match("", "\\(.*\\)\\1", "abcabcab");
    match("", "\\(a*\\)b\\1", "aabaaa");
    match("", "\\2\\(a\\)", "a");
    match("", "a\\)", "a");
    match("", "\\(a", "a");
    match("", "a\\", "a");
    match("", "^a^b$c$", "a^b$c");
    match("", "a.c", "a\nc");
    match("n", "a.c", "a\nc");
    match("n", "^b$", "a\nb\nc");
    match("", "^b$", "a\nb\nc");
    match("n", "a[^b]c", "a\nc");
    match("b", "^a", "a");
    match("f", "a$", "a");
    match("", "[a-c]*", "abcd");
    match("", "[]a]*", "a]b");
    match("", "[^]a]", "a]b");
    match("", "[a-]*", "a-b");
    match("", "[[:digit:][:upper:]]*", "4Tx");
    match("", "[[:alpha:]", "a");
    match("", "[[:nothing:]]", "a");
    match("", "[c-a]", "a");
    match("", "[[.a.]-c]*", "abc]");
    match("", "[[=b=]]", "ab");
    match("", "[a", "a");
    match("i", "aBc[x-z]", "AbCY");
    match("i", "[^a]", "Ab");
    match("e", "a|b|", "b");
    match("e", "(a|ab)(c|bcd)(d*)", "abcd");
    match("e", "(a|ab)(bcd|c)(d*)", "abcd");
    match("e", "xyz|x(y)", "xyz");
    match("e", "(wee|week)(knights|night)", "weeknights");
    match("e", "(a*)(b|abc)", "abc");
    match("e", "(a*)(ab)*(b*)", "abb");
    match("e", "((a)|(b))*", "ab");
    match("e", "(a?)(ab)?", "ab");
    match("e", "a+b?c{2}", "xaabcc");
    match("e", "(a", "a");
    match("e", "a)", "a)");
    match("e", "^(a|b)$", "b");
    match("e", "a^b", "a^b");
    match("e", "a\\^b", "a^b");
    match("e", "()", "a");
    match("e", "(^|x)y", "xy");
    match("e", "[0-9]+\\.[0-9]*", "is 3.14");
    match("e", "([a-z]+)@([a-z.]+)", "to me@there.net now");
    match("es", "a+", "xaa");
    match("e", "(a|b)*abb", "ababbabb");
    match("e", "x{0}y", "xy");
    match("e", "(ab){2,}", "ababab");
    match("e", "\\.\\*", "a.*");
    match("ei", "(foo|BAR)+", "xFooBar");
    match("", "", "abc");
    match("e", "(a*)+", "b");
    match("e", "(a*)*", "b");
    match("e", "(a|b)?c", "c");
}

static void patterns(void) {
    static const char *const all[] = {
        "*.c", "a.c", "*", ".a", "*", "a/b", "a*b", "a/b", "?", "/", "[!a]", "b", "[^a]", "b",
        "[a-c]x", "bx", "\\*", "*", "\\*", "\\*", "*/.b", "a/.b", "*/*", "a/.b", "[[:alpha:]]*", "z9",
        "[", "[", "a[", "a[", "[]-a]", "^", "**a", "ba", "", "", "a", "", "[.]a", ".a",
    };
    for (size_t i = 0; i < sizeof all / sizeof *all; i += 2) {
        printf("%s %s:", all[i], all[i + 1]);
        static const int flags[] = {0, FNM_PATHNAME, FNM_PERIOD, FNM_PATHNAME | FNM_PERIOD, FNM_NOESCAPE};
        for (int k = 0; k < 5; k++)
            printf(" %d", fnmatch(all[i], all[i + 1], flags[k]) == 0);
        printf("\n");
    }
}

static int sign(int n) {
    return n < 0 ? -1 : n > 0;
}

static void strings(void) {
    char buf[40] = "one, two,,three";
    char *rest;
    for (char *s = strtok_r(buf, ", ", &rest); s != NULL; s = strtok_r(NULL, ", ", &rest))
        printf("<%s>", s);
    printf("\n%d %d %s\n", (int)strspn("aabbc", "ab"), (int)strcspn("aabbc", "cb"), strpbrk("path/to", "/."));
    printf("%d %d %d\n", (int)strnlen("abc", 2), (int)strnlen("abc", 9), strpbrk("path", "/.") == NULL);
    char *copy = strndup("abcdef", 4);
    printf("%s %s\n", copy, strncat(copy, "zz", 0));
    free(copy);
    char *end = stpcpy(buf, "abc");
    printf("%d %d\n", (int)(end - buf), (int)(stpncpy(buf, "xy", 5) - buf));
    printf("%s %d\n", (char *)memchr("abcabc", 'c', 6), memchr("abcabc", 'c', 2) == NULL);
    printf("%s %d\n", (char *)memmem("abcabd", 6, "abd", 3), memmem("abcabd", 5, "abd", 3) == NULL);
    printf("%d %d %d %d\n", sign(strcasecmp("HeLLo", "hello")), sign(strcasecmp("a", "B")),
           sign(strncasecmp("abX", "ABy", 2)), sign(strcasecmp("ab", "a")));
    printf("%d %d %d %d\n", ffs(0), ffs(1), ffs(-8), ffs(96));
    static const char *const paths[] = {"/usr/lib", "/usr/", "usr", "/", ".", "..", "a//b//", "", "/a"};
    for (int i = 0; i < 9; i++) {
        char a[20], b[20];
        strcpy(a, paths[i]);
        strcpy(b, paths[i]);
        printf("'%s': %s", paths[i], dirname(a));
        printf(" %s\n", basename(b));
    }
}

/* Expressions that need depth: how far the ways are followed at once. */
static void depths(void) {
    static char pattern[6000], text[1001];
    for (int i = 0; i < 100; i++)
        strcat(pattern, "(");
    strcat(pattern, "a");
    for (int i = 0; i < 100; i++)
        strcat(pattern, "?)");
    regex_t re;
    regmatch_t m[2];
    printf("%d", regcomp(&re, pattern, REG_EXTENDED));
    printf(" %d", regexec(&re, "ba", 2, m, 0));
    printf(" %d %d\n", (int)m[0].rm_eo, (int)m[1].rm_eo);
    regfree(&re);
    printf("%d", regcomp(&re, "(a?){60}a{60}", REG_EXTENDED));
    memset(text, 'a', 60);
    printf(" %d", regexec(&re, text, 2, m, 0));
    printf(" %d %d\n", (int)m[0].rm_eo, (int)m[1].rm_eo);
    regfree(&re);
    memset(text, 'b', 1000);
    memset(pattern, 'b', 1000);
    pattern[1000] = 0;
    printf("%d", regcomp(&re, pattern, 0));
    printf(" %d\n", regexec(&re, text, 0, NULL, 0));
    regfree(&re);
}

int main(void) {
    expressions();
    patterns();
    strings();
    depths();
    return 0;
}
