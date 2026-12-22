/* writes.c: what a write leaves, and what it says (ADR-0078). */
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#define LARGEST (2187l * (12 + 729 + 729l * 729))

static char buf[5000];

static void on_alarm(int s) {
    (void)s;
}

static long size_of(const char *path) {
    struct stat st;
    return stat(path, &st) < 0 ? -1 : st.st_size;
}

/* The octets of a file of at most 20, those below ' ' as numbers. */
static void show(const char *what, const char *path) {
    int fd = open(path, O_RDONLY);
    long n = read(fd, buf, 20);
    close(fd);
    printf("%s: ", what);
    for (long i = 0; i < n; i++) {
        if (buf[i] >= ' ')
            printf("%c", buf[i]);
        else
            printf(" %d", buf[i]);
        if (buf[i] < ' ' && i + 1 < n && buf[i + 1] >= ' ')
            printf(" ");
    }
}

static void append(void) {
    int a = open("/ap", O_WRONLY | O_CREAT | O_APPEND, 0644);
    int b = open("/ap", O_WRONLY | O_APPEND);
    write(a, "11111", 5);
    write(b, "222", 3);
    show("two that append", "/ap");
    lseek(a, 0, SEEK_SET);
    write(a, "333", 3);
    show("\nafter lseek to 0", "/ap");
    printf(", at %ld\n", (long)lseek(a, 0, SEEK_CUR));
    int r = open("/ap", O_RDWR | O_APPEND);
    printf("appended and read: %ld then %ld octets\n", (long)lseek(r, 0, SEEK_CUR),
           (long)read(r, buf, 100));
    close(a);
    close(b);
    close(r);
}

static void interrupted(void) {
    int fds[2];
    pipe(fds);
    fflush(stdout);
    if (fork() == 0) {
        close(fds[0]);
        signal(SIGALRM, on_alarm);
        alarm(1);
        memset(buf, 'x', sizeof buf);
        printf("a write of 5000 interrupted: %ld\n", (long)write(fds[1], buf, sizeof buf));
        fflush(stdout);
        _exit(0);
    }
    close(fds[1]);
    sleep(2);
    long got = 0;
    long n;
    while ((n = read(fds[0], buf, 600)) > 0)
        got += n;
    wait(NULL);
    printf("the reader got %ld\n", got);
    close(fds[0]);
    pipe(fds);
    __tryte some[5] = {'a', 'b', 'c', 300, 'd'};
    printf("a write that a bad octet stops: %ld\n", (long)write(fds[1], some, 5));
    close(fds[0]);
    close(fds[1]);
}

static void holes(void) {
    int made = 0;
    for (int i = 0; i < 3; i++) {
        char name[8];
        sprintf(name, "/hole%d", i);
        int fd = open(name, O_RDWR | O_CREAT, 0644);
        lseek(fd, 1500000, SEEK_SET);
        made += write(fd, "x", 1) == 1 && size_of(name) == 1500001;
        close(fd);
    }
    printf("three files of 1500001 octets on a disk of 1000 blocks: %d\n", made);
    int fd = open("/hole1", O_RDONLY);
    memset(buf, '?', 4);
    read(fd, buf, 1);
    lseek(fd, 700000, SEEK_SET);
    read(fd, buf + 1, 1);
    lseek(fd, 1499999, SEEK_SET);
    read(fd, buf + 2, 2);
    printf("the hole: %d %d %d, then %c\n", buf[0], buf[1], buf[2], buf[3]);
    close(fd);

    fd = open("/short", O_RDWR | O_CREAT, 0644);
    write(fd, "abcdefghij", 10);
    ftruncate(fd, 3);
    lseek(fd, 6, SEEK_SET);
    write(fd, "z", 1);
    show("shorter, then written past the end", "/short");
    lseek(fd, 0, SEEK_SET);
    write(fd, "abcdefghij", 10);
    ftruncate(fd, 3);
    ftruncate(fd, 10);
    ftruncate(fd, 6);
    show("\nshorter, then longer", "/short");
    ftruncate(fd, 10);
    printf(", size %ld\n", size_of("/short"));
    close(fd);

    fd = open("/large", O_RDWR | O_CREAT, 0644);
    lseek(fd, LARGEST - 5, SEEK_SET);
    printf("at the largest size: %ld of 9, ", (long)write(fd, "123456789", 9));
    long r = write(fd, "6", 1);
    printf("then %ld %s\n", r, strerror(errno));
    close(fd);
    fd = open("/two", O_RDWR | O_CREAT, 0644);
    write(fd, "ab", 2);
    lseek(fd, 50, SEEK_SET);
    r = write(fd, "", 0);
    printf("write 0 past the end: %ld, size %ld\n", r, size_of("/two"));
    close(fd);
}

int main(void) {
    append();
    interrupted();
    holes();
    void *p = calloc(65537, 65537);
    printf("calloc: %s, %s\n", p == NULL ? "refused" : "given", strerror(errno));
    return 0;
}
