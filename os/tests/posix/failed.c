/* failed.c: writes that fail before they write anything, each to a file of
   its own. The test then looks at the disk. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static void fail(const char *name, long at, const void *from) {
    int fd = open(name, O_WRONLY | O_CREAT, 0644);
    lseek(fd, at, SEEK_SET);
    long n = write(fd, from, 1);
    printf("%s: %ld %s\n", name, n, strerror(errno));
    close(fd);
}

int main(void) {
    __tryte none = 300;               /* not an octet */
    fail("/first", 0, &none);
    fail("/later", 5000, &none);
    fail("/indirect", 100000, &none);
    fail("/address", 0, (const void *)8);
    return 0;
}
