/* The file calls of ADR-0042, and the environment of ADR-0041, checked
   from C: each line names a check and what it gave. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static void put(const char *path, const char *text) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    write(fd, text, strlen(text));
    close(fd);
}

static void show(const char *what, int r) {
    printf("%s: %d %s\n", what, r, r < 0 ? strerror(errno) : "");
}

static long links(const char *path) {
    struct stat st;
    return stat(path, &st) < 0 ? -1 : (long)st.st_nlink;
}

static long size(const char *path) {
    struct stat st;
    return stat(path, &st) < 0 ? -1 : (long)st.st_size;
}

int main(void) {
    printf("PATH=%s HOME=%s\n", getenv("PATH"), getenv("HOME"));
    setenv("X", "1", 1);
    setenv("X", "2", 0);
    printf("X=%s\n", getenv("X"));
    unsetenv("X");
    printf("X %s\n", getenv("X") == NULL ? "unset" : "set");
    show("setenv a=b", setenv("a=b", "1", 1));

    mkdir("/w", 0755);
    put("/w/a", "alpha\n");
    show("rename a b", rename("/w/a", "/w/b"));
    show("access a", access("/w/a", F_OK));
    show("access b", access("/w/b", F_OK));
    put("/w/c", "gamma\n");
    show("rename c over b", rename("/w/c", "/w/b"));
    printf("b holds %ld octets\n", size("/w/b"));
    mkdir("/w/d", 0755);
    mkdir("/w/d/e", 0755);
    show("rename d into d/e", rename("/w/d", "/w/d/e/f"));
    show("rename d to w/g", rename("/w/d", "/w/g"));
    show("access g/e", access("/w/g/e", F_OK));
    show("chdir g/e/..", chdir("/w/g/e/.."));
    char cwd[64];
    getcwd(cwd, sizeof cwd);
    printf("cwd %s\n", cwd);
    show("rename g/e to e", rename("/w/g/e", "/w/e"));
    struct stat up, w;
    stat("/w/e/..", &up);
    stat("/w", &w);
    printf("e/.. is /w: %d\n", up.st_ino == w.st_ino);
    show("rename b over dir e", rename("/w/b", "/w/e"));
    show("rename dir e over b", rename("/w/e", "/w/b"));
    mkdir("/w/full", 0755);
    put("/w/full/x", "x");
    show("rename g over non-empty full", rename("/w/g", "/w/full"));
    show("rename e over empty g", rename("/w/e", "/w/g"));
    show("rename missing", rename("/w/missing", "/w/z"));
    show("rename ..", rename("/w/..", "/w/z"));

    show("link b l", link("/w/b", "/w/l"));
    printf("links of b: %ld\n", links("/w/b"));
    show("link again", link("/w/b", "/w/l"));
    show("link dir", link("/w/g", "/w/m"));
    show("rename b over its link", rename("/w/b", "/w/l"));
    show("unlink l", unlink("/w/l"));
    printf("links of b: %ld\n", links("/w/b"));

    int fd = open("/w/b", O_RDWR);
    show("ftruncate 2", ftruncate(fd, 2));
    printf("size %ld\n", size("/w/b"));
    show("ftruncate 4", ftruncate(fd, 4));
    char buf[8];
    long n = read(fd, buf, sizeof buf);
    printf("read %ld: %d %d %d %d\n", n, buf[0], buf[1], buf[2], buf[3]);
    close(fd);
    show("truncate 0", truncate("/w/b", 0));
    printf("size %ld\n", size("/w/b"));
    fd = open("/w/b", O_RDONLY);
    show("ftruncate read-only", ftruncate(fd, 1));
    close(fd);
    show("ftruncate -1", truncate("/w/b", -1));

    char *many[18];
    for (int i = 0; i < 17; i++)
        many[i] = "x";
    many[17] = NULL;
    show("execve 17 arguments", execv("/bin/init", many));
    static char longs[300];
    memset(longs, 'y', sizeof longs - 1);
    char *one[3] = {"init", longs, NULL};
    show("execve 299 octets", execv("/bin/init", one));
    return 0;
}
