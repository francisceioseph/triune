/* execl.c: running a program whose arguments are those of the call. */
#include <errno.h>
#include <stdarg.h>
#include <stdlib.h>
#include <unistd.h>

/* The arguments up to NULL, arg first; ap is left after the NULL. */
static char **gather(const char *arg, va_list *ap) {
    char **all = NULL;
    int n = 0;
    for (const char *a = arg;; a = va_arg(*ap, const char *)) {
        if (n % 16 == 0) {
            char **more = realloc(all, (n + 16) * sizeof(char *));
            if (more == NULL) {
                free(all);
                errno = ENOMEM;
                return NULL;
            }
            all = more;
        }
        all[n++] = (char *)a;
        if (a == NULL)
            return all;
    }
}

static int failed(char **all) {
    int err = errno;
    free(all);
    errno = err;
    return -1;
}

int execl(const char *path, const char *arg, ...) {
    va_list ap;
    va_start(ap, arg);
    char **all = gather(arg, &ap);
    va_end(ap);
    if (all != NULL)
        execv(path, all);
    return failed(all);
}

int execlp(const char *file, const char *arg, ...) {
    va_list ap;
    va_start(ap, arg);
    char **all = gather(arg, &ap);
    va_end(ap);
    if (all != NULL)
        execvp(file, all);
    return failed(all);
}

int execle(const char *path, const char *arg, ...) {
    va_list ap;
    va_start(ap, arg);
    char **all = gather(arg, &ap);
    char *const *envp = all == NULL ? NULL : va_arg(ap, char *const *);
    va_end(ap);
    if (all != NULL)
        execve(path, all, envp);
    return failed(all);
}
