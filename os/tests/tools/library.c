// What the parts of the C library that are linked with it do: the test compiles them with
// cc as well.
#include <crypt.h>
#include <fnmatch.h>
#include <getopt.h>
#include <regex.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <time.h>
#include <wctype.h>

static void match(const char *pattern, const char *text) {
    regex_t r;
    regmatch_t m[4];
    int e = regcomp(&r, pattern, REG_EXTENDED);
    printf("%s ~ %s:", text, pattern);
    if (e != 0) {
        char why[80];
        regerror(e, &r, why, sizeof why);
        printf(" %s\n", why);
        return;
    }
    if (regexec(&r, text, 4, m, 0) == 0)
        for (int i = 0; i < 4; i++)
            printf(" %d-%d", (int)m[i].rm_so, (int)m[i].rm_eo);
    printf("\n");
    regfree(&r);
}

int main(int argc, char **argv) {
    match("(a|b)*c", "xxababcd");
    match("^([a-z]+)-([0-9]{2,3})$", "word-123");
    match("[[:upper:]]([^x]|x{2})", "abQxxy");
    match("(", "abc");
    match("(ab|a)(bcd|c)?", "abcd");
    printf("%d %d %d\n", fnmatch("*.[ch]", "stdio.h", 0), fnmatch("a?c", "abd", 0), fnmatch("[!a-c]*", "dog", 0));
    printf("%s\n", crypt("a password", "$5$salt$"));
    char s[40] = "one two,three";
    for (char *p = strtok(s, " ,"); p; p = strtok(NULL, " ,"))
        printf("[%s]", p);
    printf(" %d %d\n", strcasecmp("Hello", "hELLO") == 0, (int)strspn("aabbc", "ab"));
    char b[20];
    memset(b, 'x', 19);
    b[19] = 0;
    memmove(b + 3, "hello", 5);
    printf("%s %s\n", b, strstr("a needle here", "need"));
    time_t t = 1000000000;
    struct tm *tm = gmtime(&t);
    strftime(s, sizeof s, "%Y-%m-%d %H:%M:%S %a", tm);
    printf("%s %ld\n", s, (long)mktime(tm));
    int c;
    char *words[] = { "p", "-ab", "x", "-c", "rest", NULL };
    while ((c = getopt(5, words, "ab:c")) != -1)
        printf("%c%s ", c, optarg && c == 'b' ? optarg : "");
    printf("%d\n", optind);
    printf("%d %d\n", (int)towupper(L'\351'), iswalpha(L'7') != 0);
    return argc;
}
