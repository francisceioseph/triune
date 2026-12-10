/* ls: lists directories, sorted by name. -a shows names that begin with
   '.'; -l shows the type, links and size of each. */
#include <dirent.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

static int all;
static int longform;

static void show(const char *dir, const char *name) {
    if (!longform) {
        printf("%s\n", name);
        return;
    }
    char path[256];
    snprintf(path, sizeof path, "%s/%s", dir, name);
    struct stat st;
    if (stat(path, &st) < 0) {
        printf("?          ? %8s %s\n", "?", name);
        return;
    }
    char type = S_ISDIR(st.st_mode) ? 'd' : S_ISCHR(st.st_mode) ? 'c' : '-';
    printf("%c %3u %8ld %s\n", type, st.st_nlink, st.st_size, name);
}

static int list(const char *path) {
    struct stat st;
    if (stat(path, &st) < 0) {
        fprintf(stderr, "ls: %s: %s\n", path, strerror(errno));
        return 1;
    }
    if (!S_ISDIR(st.st_mode)) {
        show(".", path);
        return 0;
    }
    DIR *d = opendir(path);
    if (d == NULL) {
        fprintf(stderr, "ls: %s: %s\n", path, strerror(errno));
        return 1;
    }
    char *names[256];
    int n = 0;
    struct dirent *e;
    while ((e = readdir(d)) != NULL && n < 256) {
        if (e->d_name[0] == '.' && !all)
            continue;
        names[n] = strdup(e->d_name);
        n++;
    }
    closedir(d);
    for (int i = 1; i < n; i++) {
        char *x = names[i];
        int j = i - 1;
        while (j >= 0 && strcmp(names[j], x) > 0) {
            names[j + 1] = names[j];
            j--;
        }
        names[j + 1] = x;
    }
    for (int i = 0; i < n; i++) {
        show(path, names[i]);
        free(names[i]);
    }
    return 0;
}

int main(int argc, char **argv) {
    int i = 1;
    for (; i < argc && argv[i][0] == '-'; i++) {
        for (char *f = argv[i] + 1; *f; f++) {
            if (*f == 'a')
                all = 1;
            else if (*f == 'l')
                longform = 1;
            else {
                fprintf(stderr, "ls: unknown option -%c\n", *f);
                return 2;
            }
        }
    }
    if (i == argc)
        return list(".");
    int status = 0;
    for (; i < argc; i++)
        status |= list(argv[i]);
    return status;
}
