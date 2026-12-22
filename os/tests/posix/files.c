/* The file calls of ADR-0042, the environment of ADR-0041, and the limits of
   execve and /dev/null of ADR-0074, checked
   from C: each line names a check and what it gave. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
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

/* execve takes 8192 octets of strings, their 0s and 8 for each pointer
   (ADR-0074). With a path that names nothing, a call within the limit gives
   ENOENT and one past it E2BIG. */
static void limits(const char *self) {
    static char *many[912];
    static char one[8200];
    static char two[8200];
    for (int i = 0; i < 911; i++)
        many[i] = "";
    show("execve 911 empty arguments", execve("/nothing", many, NULL));
    many[910] = NULL;
    show("execve 910 empty arguments", execve("/nothing", many, NULL));
    memset(one, 'y', 8184);
    char *args[2] = {one, NULL};
    show("execve 8184 octets", execve("/nothing", args, NULL));
    one[8183] = 0;
    show("execve 8183 octets", execve("/nothing", args, NULL));
    one[4000] = 0;
    memset(two, 'z', 4175);
    char *vars[2] = {two, NULL};
    show("execve 4000 and 4175 octets", execve("/nothing", args, vars));
    two[4174] = 0;
    show("execve 4000 and 4174 octets", execve("/nothing", args, vars));
    char *bad[2] = {(char *)1, NULL};
    show("execve a bad pointer", execve("/nothing", bad, NULL));
    fflush(stdout);
    if (fork() == 0)
        execve(self, many, NULL);
    wait(NULL);
    if (fork() == 0)
        execve(self, args, vars);
    wait(NULL);
}

/* What the program says when limits() runs it, with as much as fits. */
static int started(int argc, char *argv[]) {
    if (argc == 910) {
        int empty = 0;
        for (int i = 0; i < argc; i++)
            empty += argv[i][0] == 0;
        printf("started with %d arguments, %d empty, then %d\n", argc, empty, argv[argc] == NULL);
        return 1;
    }
    if (argc == 1 && argv[0][0] == 'y') {
        printf("started with %d and %d octets, %c %c\n", (int)strlen(argv[0]),
               (int)strlen(environ[0]), argv[0][3999], environ[0][4173]);
        return 1;
    }
    return 0;
}

/* /dev/null is empty, and takes everything (ADR-0074). */
static void device(void) {
    int fd = open("/dev/null", O_RDWR | O_CREAT | O_TRUNC, 0644);
    char buf[4] = "abc";
    printf("null: write %d, ", (int)write(fd, buf, 3));
    printf("read %d, ", (int)read(fd, buf, 3));
    printf("lseek %d, %s\n", (int)lseek(fd, 5, SEEK_SET), buf);
    struct stat st;
    fstat(fd, &st);
    printf("null: device %d, size %d\n", S_ISCHR(st.st_mode), (int)st.st_size);
    show("null: ftruncate", ftruncate(fd, 0));
    show("null: ioctl", isatty(fd) ? 0 : -1);
    close(fd);
}

int main(int argc, char *argv[]) {
    if (started(argc, argv))
        return 0;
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

    limits("/bin/sh");
    device();
    return 0;
}
