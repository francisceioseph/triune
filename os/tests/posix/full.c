/* A full disk: mkdir says so, and leaves nothing behind; a directory that
   goes gives its block back. Each line names a
   check and what it gave. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static char block[2187];

static void show(const char *what, int r) {
    printf("%s: %d %s\n", what, r, r < 0 ? strerror(errno) : "");
}

static long links(const char *path) {
    struct stat st;
    return stat(path, &st) < 0 ? -1 : (long)st.st_nlink;
}

/* Writes one octet, which takes a block, in a new file. */
static int one(const char *path) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0)
        return -1;
    int r = (int)write(fd, "x", 1);
    close(fd);
    return r;
}

/* Writes files until no block is free. */
static void fill(void) {
    char path[8] = "/fill0";
    for (int i = 0; i < 9; i++) {
        path[5] = (char)('0' + i);
        int fd = open(path, O_WRONLY | O_CREAT, 0644);
        while (write(fd, block, sizeof block) > 0)
            ;
        close(fd);
    }
}

int main(void) {
    /* A directory whose only block is full: 243 records of 9 trytes. */
    mkdir("/p", 0755);
    one("/one");
    one("/two");
    char name[8] = "/p/000";
    for (int i = 0; i < 241; i++) {
        name[3] = (char)('0' + i / 100);
        name[4] = (char)('0' + i / 10 % 10);
        name[5] = (char)('0' + i % 10);
        if (link("/one", name) < 0)
            show(name, -1);
    }
    printf("links of /: %ld\n", links("/"));
    fill();
    show("no block: write", one("/w"));
    unlink("/w");

    /* More times than there are inodes, so that none may be lost. */
    int failed = 0;
    for (int i = 0; i < 120; i++)
        failed += mkdir("/d", 0755) < 0 && errno == ENOSPC;
    printf("no block: mkdir failed %d times\n", failed);
    show("access d", access("/d", F_OK));
    printf("links of /: %ld\n", links("/"));

    /* One block: enough for the new directory, not for its line in /p. */
    unlink("/two");
    failed = 0;
    for (int i = 0; i < 120; i++)
        failed += mkdir("/p/d", 0755) < 0 && errno == ENOSPC;
    printf("one block: mkdir in p failed %d times\n", failed);
    show("access p/d", access("/p/d", F_OK));
    printf("links of p: %ld\n", links("/p"));

    /* The block is still free. */
    show("one block: mkdir", mkdir("/d", 0755));
    show("access d/..", access("/d/..", F_OK));
    printf("links of /: %ld\n", links("/"));
    show("mkdir d/e", mkdir("/d/e", 0755));
    show("rmdir d", rmdir("/d"));
    printf("links of /: %ld\n", links("/"));

    /* A directory of the image gives its block back. */
    show("the last block: write", one("/w"));
    unlink("/dev/console");
    unlink("/dev/screen");
    unlink("/dev/pointer");
    unlink("/dev/null");
    unlink("/dev/processes");
    unlink("/dev/trace");
    unlink("/dev/network");
    unlink("/dev/tty");
    unlink("/dev/ptmx");
    for (int i = 0; i < 8; i++) {
        char name[16];
        sprintf(name, "/dev/pts/%d", i);
        unlink(name);
    }
    rmdir("/dev/pts");
    one("/x");                    /* takes the block of pts */
    show("rmdir dev", rmdir("/dev"));
    show("write", one("/v"));
    unlink("/v");

    /* So does one that a rename replaces. */
    mkdir("/a", 0755);
    printf("links of a: %ld\n", links("/a"));
    unlink("/w");
    mkdir("/b", 0755);
    show("no block: write", one("/v"));
    show("rename a over b", rename("/a", "/b"));
    show("write", one("/v"));
    printf("links of /: %ld, of b: %ld\n", links("/"), links("/b"));
    return 0;
}
