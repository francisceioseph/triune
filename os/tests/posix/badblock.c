/* badblock.c: a disk with blocks that cannot be read (ADR-0077): the
   second of /data, and the one with the entries of /bad. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static void show(const char *what, long r) {
    printf("%s: %ld %s\n", what, r, r < 0 ? strerror(errno) : "");
}

int main(void) {
    static char buf[3000];
    int fd = open("/data", O_RDONLY);
    show("read 3000", read(fd, buf, sizeof buf));
    show("read on", read(fd, buf, sizeof buf));
    close(fd);
    show("open in a bad folder", open("/bad/inside", O_RDONLY));
    show("make in a bad folder", open("/bad/new", O_WRONLY | O_CREAT, 0644));
    show("remove a bad folder", rmdir("/bad"));
    fd = open("/new", O_WRONLY | O_CREAT, 0644);
    show("a new file", write(fd, "ok", 2));
    return 0;
}
