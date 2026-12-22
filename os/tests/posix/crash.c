/* crash.c: changes files in many ways. The test stops the machine after each
   write to the disk (ADR-0084). At every moment /now/data is whole: its three
   blocks hold one letter. On a disk that a stop left, says what it finds. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define SIZE 6000
#define ROUNDS 20

static char page[SIZE];

static void must(int ok, const char *what) {
    if (!ok) {
        printf("%s: %s\n", what, strerror(errno));
        exit(1);
    }
}

static void write_whole(const char *path, int letter) {
    memset(page, letter, SIZE);
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    must(fd >= 0, path);
    must(write(fd, page, SIZE) == SIZE, "write");
    must(close(fd) == 0, "close");
}

/* The letter that fills /now/data, or '?'. */
static int letter(void) {
    int fd = open("/now/data", O_RDONLY);
    if (fd < 0)
        return '-';
    int n = read(fd, page, SIZE);
    close(fd);
    for (int i = 1; i < n; i++) {
        if (page[i] != page[0])
            return '?';
    }
    return n == SIZE ? page[0] : '?';
}

static void change(int round) {
    char a[40], b[40];
    int l = 'a' + round;
    write_whole("/new", l);
    if (round == 0)
        must(mkdir("/now", 0755) == 0, "mkdir");
    must(rename("/new", "/now/data") == 0, "rename");
    /* Directories that move, over an empty one too. */
    sprintf(a, "/d%d", round);
    sprintf(b, "/now/d%d", round % 3);
    must(mkdir(a, 0755) == 0, "mkdir");
    must(rename(a, b) == 0, "rename a directory");
    /* A second name, and a file that is open when its last name goes. */
    must(link("/now/data", "/now/again") == 0, "link");
    must(unlink("/now/again") == 0, "unlink");
    write_whole("/gone", l);
    int fd = open("/gone", O_RDWR);
    must(unlink("/gone") == 0, "unlink");
    must(ftruncate(fd, 100000) == 0, "ftruncate");
    must(lseek(fd, 90000, SEEK_SET) == 90000 && write(fd, "x", 1) == 1, "a hole");
    /* A long file, through the indirect block, and shorter. */
    sprintf(a, "/long%d", round % 2);
    int longer = open(a, O_WRONLY | O_CREAT | O_APPEND, 0644);
    for (int i = 0; i < 5; i++)
        must(write(longer, page, SIZE) == SIZE, "write");
    must(ftruncate(longer, 7000 * (round % 4)) == 0, "ftruncate");
    if (round % 4 == 1) {
        must(fsync(longer) == 0, "fsync");
        printf("kept %c\n", l);
        fflush(stdout);
    }
    close(longer);
    if (round % 5 == 4)
        must(unlink(a) == 0, "unlink");
    close(fd);
}

int main(void) {
    int found = letter();
    if (found != '-') {
        printf("found %c\n", found);
        write_whole("/now/data", 'z');
        sync();
        printf("then %c\n", letter());
        return 0;
    }
    must(fsync(1) < 0 && errno == EINVAL, "fsync of the console");
    must(fsync(9) < 0 && errno == EBADF, "fsync of nothing");
    for (int i = 0; i < ROUNDS; i++)
        change(i);
    printf("done\n");
    return 0;
}
