/* text.c: UTF-8, wide characters, and patterns of them (ADR-0096). The output
   is that of the GNU C library in the locale C.UTF-8, but for what __triune__ sets
   apart, and for two lines where that library does not do what POSIX says: ??
   does not match one character, and the first (é|ée) is the longer. */
#include <errno.h>
#include <fnmatch.h>
#include <langinfo.h>
#include <limits.h>
#include <locale.h>
#include <regex.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <wchar.h>
#include <wctype.h>

static void units(const char *title, const wchar_t *s) {
    printf("%s:", title);
    for (; *s != 0; s++)
        printf(" %x", (unsigned)*s);
    printf("\n");
}

static void converts(void) {
    static const char *const good[] = {"a", "ç", "€", "😀", "\xf4\x8f\xbf\xbf", "\xed\x9f\xbf"};
    for (int i = 0; i < 6; i++) {
        wchar_t c;
        char back[MB_LEN_MAX + 1];
        int n = mbtowc(&c, good[i], strlen(good[i]));
        int m = wctomb(back, c);
        printf("%d %x %d %d\n", n, (unsigned)c, m, memcmp(back, good[i], m));
    }
    /* What is no character: alone, too long, half a pair, too large, cut. */
    static const char *const bad[] = {"\x80", "\xc0\x80", "\xe0\x9f\xbf", "\xed\xa0\x80", "\xc3(", "\xff"};
    for (int i = 0; i < 6; i++) {
        mbstate_t state = {0};
        wchar_t c;
        errno = 0;
        int n = (int)mbrtowc(&c, bad[i], strlen(bad[i]), &state);
        printf("%d%s ", n, errno == EILSEQ ? "!" : "");
    }
    printf("\n");
    /* One octet at a time. */
    mbstate_t state = {0};
    const char *s = "\xf0\x9f\x98\x80";
    for (int i = 0; i < 4; i++) {
        wchar_t c = 0;
        int n = (int)mbrtowc(&c, s + i, 1, &state);
        printf("%d %x %d, ", n, (unsigned)c, mbsinit(&state) != 0);
    }
    printf("\n");
    wchar_t w[32];
    char t[32];
    printf("%d %d\n", (int)mbstowcs(NULL, "três é 3", 0), (int)mbstowcs(w, "três é 3", 32));
    units("three", w);
    printf("%d %s\n", (int)wcstombs(t, w, sizeof t), t);
    printf("%d %.3s\n", (int)wcstombs(t, L"aé€", 5), t);
    printf("%d %d\n", (int)mbstowcs(w, "a\xff", 32), (int)wcstombs(t, L"\xd800", 32));
    printf("%d %d %d\n", btowc('a'), btowc(0xe7), wctob(0xe7));
    printf("%d %s\n", (int)MB_CUR_MAX > 3, nl_langinfo(CODESET));
}

static void classes(void) {
    static const wchar_t some[] = L"aZ9 é\u00c7ß×\u00a0\u4e2d\u0394\u0436\uff21\u2028€\u0131";
    for (const wchar_t *p = some; *p != 0; p++) {
        printf("%x%s%s%s%s%s%s%s %x %x %d\n", (unsigned)*p, iswalpha(*p) ? " alpha" : "",
               iswdigit(*p) ? " digit" : "", iswupper(*p) ? " upper" : "",
               iswlower(*p) ? " lower" : "", iswspace(*p) ? " space" : "",
               iswpunct(*p) ? " punct" : "", iswprint(*p) ? " print" : "",
               (unsigned)towupper(*p), (unsigned)towlower(*p), wcwidth(*p));
    }
    printf("%d %d\n", wcswidth(L"a\u0301中b", 9), wcswidth(L"a\tb", 9));
    printf("%d %d %x\n", iswctype(L'É', wctype("upper")) != 0, (int)wctype("none"),
           (unsigned)towctrans(L'É', wctrans("tolower")));
}

static void strings(void) {
    wchar_t a[32], *rest;
    wcscpy(a, L"um, dois,  três");
    for (wchar_t *w = wcstok(a, L", ", &rest); w != NULL; w = wcstok(NULL, L", ", &rest))
        printf("[%ls]", w);
    printf("\n%d %d %d\n", (int)wcslen(L"ação"), wcscmp(L"é", L"z") > 0, wcscasecmp(L"AÇÃO", L"ação"));
    printf("%ls %ls %d\n", wcschr(L"ação", L'ã'), wcsstr(L"ação", L"ão"), (int)wcscspn(L"ação", L"õã"));
    wchar_t *end;
    long n = wcstol(L"  -42é", &end, 10);
    printf("%ld %ls\n", n, end);
    double d = wcstod(L"2.5e1x", &end);
    printf("%g %ls\n", d, end);
}

static void prints(void) {
    printf("[%lc][%5lc][%-4lc]\n", L'é', L'€', L'a');
    printf("[%ls][%.4ls][%8ls][%-6ls]\n", L"três", L"três", L"três", L"é");
    printf("[%.3s]\n", "abç" + 1);
    errno = 0;
    printf("%d", snprintf(NULL, 0, "%lc", (wint_t)0xd800));
    printf(" %d\n", errno == EILSEQ);
    wchar_t w[16];
    int n = swprintf(w, 16, L"é%5s|%.2s|%d", "ç", "ção", 7);
    printf("%d %ls\n", n, w);
    printf("%d\n", swprintf(w, 4, L"%d", 12345));
    char t[16];
    int k = sscanf("é1 três ok", "%lc%d %ls %[a-z]", w, &n, w + 2, t);
    printf("%d %x %d %ls %s\n", k, (unsigned)w[0], n, w + 2, t);
    k = sscanf("ééa", "%l[é]%s", w, t);
    printf("%d %ls %s\n", k, w, t);
}

static void streams(void) {
    FILE *f = fopen("wide", "w");
    fputws(L"olá\n€", f);
    fclose(f);
    f = fopen("wide", "a");
    fputs("\xc3(", f);
    fclose(f);
    f = fopen("wide", "r");
    wchar_t line[16];
    units("line", fgetws(line, 16, f));
    wint_t c = fgetwc(f);
    printf("%x", (unsigned)c);
    ungetwc(c, f);
    printf(" %x", (unsigned)fgetwc(f));
    errno = 0;
    c = fgetwc(f);
    printf(" %d %d\n", c == WEOF, errno == EILSEQ);
    fclose(f);
    f = fopen("wide", "r");
    printf("%c", fgetc(f));
    printf("%c", ungetc('u', f));
    printf("%c", fgetc(f));
    printf("%c\n", fgetc(f));
    fclose(f);
    unlink("wide");
}

static void match(const char *pattern, const char *text, int flags) {
    regex_t re;
    regmatch_t m[3];
    if (regcomp(&re, pattern, flags) != 0) {
        printf("%s: wrong\n", pattern);
        return;
    }
    if (regexec(&re, text, 3, m, 0) != 0)
        printf("%s: no\n", pattern);
    else
        printf("%s: %d-%d %d-%d\n", pattern, (int)m[0].rm_so, (int)m[0].rm_eo, (int)m[1].rm_so, (int)m[1].rm_eo);
    regfree(&re);
}

static void patterns(void) {
    static const char *const names[] = {"é", "aé", "éa", "ç", "€"};
    static const char *const globs[] = {"?", "??", "*é", "[é-ê]", "[!a-z]", "[[:alpha:]]", "é*", "[[=é=]]a"};
    for (int i = 0; i < 8; i++) {
        printf("%s ", globs[i]);
        for (int j = 0; j < 5; j++)
            printf("%d", fnmatch(globs[i], names[j], 0) == 0);
        printf("\n");
    }
    int e = REG_EXTENDED, i = REG_ICASE;
    match("^.$", "ç", e);
    match("^(.)(.)$", "é€", e);
    match("a.c", "xaéc", e);
    match("[àé]+", "eéàa", e);
    match("[^a-z]+", "abéàc", e);
    match("[[:alpha:]]+", "1ção2", e);
    match("[[:upper:]]", "éÉ", e);
    match("ÇÃO", "a ção", i);
    match("[ç]", "AÇ", i);
    match("[^ç]", "Çx", i);
    match("é{2}", "éé", e);
    match("(.)\\1", "abéé", e);
    match("(é)\\1", "éÉ", e | i);
    match("ação", "a ação", 0);
    match("(é|ée)(.*)", "éea", e);
    match("[é", "é", e);
    match("[ç-a]", "é", e);
}

int main(void) {
    setlocale(LC_ALL, "C.UTF-8");
    converts();
    classes();
    strings();
    prints();
    streams();
    patterns();
#ifdef __triune__
    printf("%s %d\n", setlocale(LC_ALL, ""), setlocale(LC_ALL, "pt_BR.UTF-8") == NULL);
    printf("%s\n", localeconv()->decimal_point);
    printf("%d %d %d\n", fnmatch("?", "\xff", 0), fnmatch("??", "\xc3(", 0), fnmatch("[\xff]", "\xff", 0));
    wchar_t c;
    printf("%d %d %d\n", mbtowc(&c, "\xf4\x90\x80\x80", 4), iswalpha(0x301) != 0, wcwidth(0x301));
    match("^..$", "\xc3(", REG_EXTENDED);
    regex_t re;
    printf("%d", regcomp(&re, "\x80", 0));
    printf(" %d %d\n", regexec(&re, "\xc2\x80", 0, NULL, 0), regexec(&re, "a\x80", 0, NULL, 0));
    regfree(&re);
#endif
    return 0;
}
