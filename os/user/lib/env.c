/* env.c: the start of a program, and its environment (os/interface.md §1).

   environ points at the array the kernel left on the stack until a
   program changes it: then setenv, unsetenv and putenv copy the array to
   the heap, once, and keep it there. */
#include <errno.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

char **environ;

/* Whether environ is the copy on the heap, and how many entries it has
   room for, its NULL excluded. */
static int owned;
static size_t room;

/* Called by _start with the registers the kernel set, and the program's
   main, which it runs: exits with its result. */
_Noreturn void __start(int argc, char **argv, char **envp,
                       int (*main)(int argc, char **argv, char **envp)) {
    environ = envp;
    exit(main(argc, argv, envp));
}

/* The length of the name of the variable "name=value" s, or of a name
   that has no "=". */
static size_t name_length(const char *s) {
    size_t n = 0;
    while (s[n] != 0 && s[n] != '=')
        n++;
    return n;
}

/* The index of the entry of environ named name, of length n, or −1. */
static long find(const char *name, size_t n) {
    if (environ == NULL)
        return -1;
    for (long i = 0; environ[i] != NULL; i++) {
        if (strncmp(environ[i], name, n) == 0 && environ[i][n] == '=')
            return i;
    }
    return -1;
}

static size_t count(void) {
    size_t n = 0;
    while (environ != NULL && environ[n] != NULL)
        n++;
    return n;
}

/* Makes room for one more entry in environ. Returns 0, or −1 with
   errno set if memory runs out. */
static int grow(void) {
    size_t n = count();
    if (owned && n < room)
        return 0;
    size_t want = n + 8;
    char **v = malloc((want + 1) * sizeof(char *));
    if (v == NULL) {
        errno = ENOMEM;
        return -1;
    }
    for (size_t i = 0; i < n; i++)
        v[i] = environ[i];
    v[n] = NULL;
    if (owned)
        free(environ);
    environ = v;
    owned = 1;
    room = want;
    return 0;
}

char *getenv(const char *name) {
    long i = find(name, strlen(name));
    return i < 0 ? NULL : environ[i] + strlen(name) + 1;
}

/* Puts s, "name=value", into environ itself, as POSIX says. */
int putenv(char *s) {
    size_t n = name_length(s);
    if (n == 0 || s[n] != '=') {
        errno = EINVAL;
        return -1;
    }
    long i = find(s, n);
    if (i >= 0) {
        environ[i] = s;
        return 0;
    }
    if (grow() < 0)
        return -1;
    size_t k = count();
    environ[k] = s;
    environ[k + 1] = NULL;
    return 0;
}

int setenv(const char *name, const char *value, int overwrite) {
    size_t n = strlen(name);
    if (n == 0 || name_length(name) != n) {
        errno = EINVAL;
        return -1;
    }
    if (!overwrite && find(name, n) >= 0)
        return 0;
    char *s = malloc(n + strlen(value) + 2);
    if (s == NULL) {
        errno = ENOMEM;
        return -1;
    }
    strcpy(s, name);
    s[n] = '=';
    strcpy(s + n + 1, value);
    return putenv(s);
}

int unsetenv(const char *name) {
    size_t n = strlen(name);
    if (n == 0 || name_length(name) != n) {
        errno = EINVAL;
        return -1;
    }
    long i = find(name, n);
    if (i < 0)
        return 0;
    if (grow() < 0)
        return -1;
    while (environ[i] != NULL) {
        environ[i] = environ[i + 1];
        i++;
    }
    return 0;
}

/* As getenv, but not in a program that runs as another than who started it. */
char *secure_getenv(const char *name) {
    return getuid() != geteuid() || getgid() != getegid() ? NULL : getenv(name);
}
