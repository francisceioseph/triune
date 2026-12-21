/* paths.c: many open files, and what is wrong with a path (ADR-0077). */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#define CHILDREN 4
#define FILES 13

static void show(const char *what, long r) {
    printf("%s: %ld %s\n", what, r, r < 0 ? strerror(errno) : "");
}

static void show_cwd(const char *what, size_t size) {
    char path[64];
    if (getcwd(path, size) == NULL)
        show(what, -1);
    else
        printf("%s: %s\n", what, path);
}

/* Opens path, made if missing, and closes it. */
static int make(const char *path) {
    int fd = open(path, O_WRONLY | O_CREAT);
    if (fd < 0)
        return -1;
    close(fd);
    return 0;
}

int main(void) {
    int all = 0;
    int ready[2];
    pipe(ready);
    for (int c = 0; c < CHILDREN; c++) {
        if (fork() == 0) {
            /* Of the 16 descriptors, 1, 2 and the pipe's end stay open. */
            close(ready[0]);
            close(0);
            int n = 0;
            for (int i = 0; i < FILES; i++) {
                char name[16];
                sprintf(name, "/f%d_%d", c, i);
                n += open(name, O_RDWR | O_CREAT) >= 0;
            }
            write(ready[1], n == FILES ? "y" : "n", 1);
            sleep(1);             /* with every file open */
            _exit(0);
        }
    }
    close(ready[1]);
    char answer;
    while (read(ready[0], &answer, 1) == 1)
        all += answer == 'y';
    close(ready[0]);
    while (wait(NULL) > 0) {
    }
    printf("%d children opened %d files each\n", all, FILES);

    show("a name of 24", make("/abcdefghijklmnopqrstuvwx"));
    show("a name of 25", make("/abcdefghijklmnopqrstuvwxy"));
    show("a folder of 25", make("/abcdefghijklmnopqrstuvwxy/z"));
    char path[129];
    for (int i = 0; i < 128; i++)
        path[i] = i % 8 == 0 ? '/' : 'p';
    path[127] = 0;
    show("a path of 127", open(path, O_RDONLY));
    path[127] = 'p';
    path[128] = 0;
    show("a path of 128", open(path, O_RDONLY));
    make("/file");
    show("a file as a folder", open("/file/x", O_RDONLY));
    show("a file with a slash", open("/file/", O_RDONLY));
    show("a missing folder", make("/none/x"));

    mkdir("/d1", 0755);
    mkdir("/d1/in", 0755);
    chdir("/d1/in");
    show_cwd("cwd", 64);
    rename("/d1", "/d2");
    show_cwd("cwd after a rename", 64);
    show_cwd("cwd in 6 octets", 6);
    rmdir("/d2/in");
    show_cwd("cwd removed", 64);
    show("a file in a removed folder", make("lost"));
    chdir("/");
    show_cwd("cwd at the root", 64);
    return 0;
}
