/* links.c: symbolic links, long names, large files and the three times
   (ADR-0085). */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

static const char *why(int failed) {
    return failed ? strerror(errno) : "ok";
}

static void make(const char *path, const char *text) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    write(fd, text, strlen(text));
    close(fd);
}

static const char *shown(const char *path, int flags) {
    static char buf[200];
    int fd = open(path, O_RDONLY | flags);
    if (fd < 0)
        return strerror(errno);
    int n = read(fd, buf, sizeof buf - 1);
    if (n < 0)
        return strerror(errno);
    buf[n] = 0;
    close(fd);
    return buf;
}

static void links(void) {
    char buf[PATH_MAX];
    struct stat st, l;
    mkdir("/d", 0755);
    make("/d/f", "data");
    printf("symlink: %s, again: %s\n", why(symlink("f", "/d/l") < 0),
           why(symlink("f", "/d/l") < 0));
    printf("through it: %s; O_NOFOLLOW: %s\n", shown("/d/l", 0), shown("/d/l", O_NOFOLLOW));
    stat("/d/l", &st);
    lstat("/d/l", &l);
    printf("stat %o %d, lstat %o %d\n", st.st_mode, (int)st.st_size, l.st_mode, (int)l.st_size);
    int n = readlink("/d/l", buf, 1);
    printf("readlink: %d %c, of a file: %s\n", n, buf[0], why(readlink("/d/f", buf, 9) < 0));
    /* A link to a directory: absolute, relative, and with "..". */
    symlink("/d", "/dir");
    symlink("../d/../dir", "/d/up");
    printf("in directories: %s %s %s\n", shown("/dir/l", 0), shown("/d/up/up/f", 0),
           shown("/dir/", O_DIRECTORY));
    printf("as a directory: %s, %s\n", shown("/dir", O_NOFOLLOW), shown("/d/l/", 0));
    chdir("/dir");
    printf("working directory: %s\n", getcwd(buf, sizeof buf));
    chdir("/");
    /* Links to nothing, and round and round. */
    symlink("/made", "/dangling");
    printf("dangling: %s, access: %s\n", shown("/dangling", 0), why(access("/dangling", 0) < 0));
    printf("O_EXCL: %s\n", why(open("/dangling", O_WRONLY | O_CREAT | O_EXCL, 0644) < 0));
    printf("O_NOFOLLOW: %s\n", why(open("/dangling", O_WRONLY | O_CREAT | O_NOFOLLOW, 0644) < 0));
    printf("mkdir: %s\n", why(mkdir("/dangling", 0755) < 0));
    make("/dangling", "through");
    printf("made: %s\n", shown("/made", 0));
    symlink("loop", "/loop");
    printf("loop: %s, inside: %s\n", shown("/loop", 0), shown("/loop/x", 0));
    symlink("made", "/s0");
    for (int i = 1; i <= 8; i++) {
        char a[8], b[8];
        sprintf(a, "s%d", i - 1);
        sprintf(b, "/s%d", i);
        symlink(a, b);
    }
    printf("8 links: %s, 9: %s\n", shown("/s7", 0), shown("/s8", 0));
    printf("empty: %s\n", why(symlink("", "/empty") < 0));
    memset(buf, 'x', PATH_MAX);
    buf[PATH_MAX - 1] = 0;
    printf("1023 octets: %s, ", why(symlink(buf, "/long") < 0));
    printf("%d, ", (int)readlink("/long", buf, PATH_MAX));
    printf("through it: %s\n", shown("/long", 0));
    /* What names the link and not its target. */
    link("/d/l", "/d/hard");
    lstat("/d/hard", &l);
    printf("a hard link to a link: %o, links %d\n", l.st_mode, l.st_nlink);
    rename("/d/hard", "/d/moved");
    printf("moved: %s, ", why(lstat("/d/moved", &l) < 0));
    unlink("/d/moved");
    unlink("/d/l");
    printf("the file stays: %s\n", shown("/d/f", 0));
    printf("rmdir of a link: %s, unlink with a slash: %s\n", why(rmdir("/dir") < 0),
           why(unlink("/dir/") < 0));
    unlink("/dir");
    printf("the directory stays: %s\n", shown("/d/f", 0));
}

/* Names of every length: some go, others take their room, and each is seen
   once by who reads the directory meanwhile. */
static void names(void) {
    char path[300], name[300];
    mkdir("/n", 0755);
    make("/one", "1");            /* the names are of one file */
    int made = 0;
    for (int n = 1; n <= NAME_MAX; n++) {
        memset(name, 'a' + n % 26, n);
        name[n] = 0;
        sprintf(path, "/n/%s", name);
        made += link("/one", path) == 0;
    }
    printf("names: %d, ", made);
    memset(name, 'x', 256);
    name[256] = 0;
    sprintf(path, "/n/%s", name);
    printf("256 octets: %s\n", why(open(path, O_WRONLY | O_CREAT, 0644) < 0));
    struct stat st;
    stat("/n", &st);
    int before = (int)st.st_size;
    /* Removes every name of an odd length while reading. */
    int seen = 0;
    int sum = 0;
    DIR *d = opendir("/n");
    struct dirent *e;
    while ((e = readdir(d)) != NULL) {
        int n = (int)strlen(e->d_name);
        if (e->d_name[0] == '.')
            continue;
        seen++;
        sum += n;
        if (n % 2 == 1) {
            sprintf(path, "/n/%s", e->d_name);
            unlink(path);
        }
    }
    closedir(d);
    printf("seen %d, of %d octets\n", seen, sum);
    int again = 0;
    for (int n = 1; n <= NAME_MAX; n += 2) {
        memset(name, 'A' + n % 26, n);
        name[n] = 0;
        sprintf(path, "/n/%s", name);
        again += link("/one", path) == 0;
    }
    stat("/n", &st);
    printf("made again: %d, the directory %s\n", again,
           st.st_size <= before + 2187 ? "did not grow by more than a block" : "grew");
    d = opendir("/n");
    seen = 0;
    while ((e = readdir(d)) != NULL) {
        if (e->d_name[0] == '.')
            continue;
        seen++;
        sprintf(path, "/n/%s", e->d_name);
        if (unlink(path) < 0)
            printf("unlink %s: %s\n", path, strerror(errno));
    }
    closedir(d);
    stat("/one", &st);
    printf("removed %d, rmdir: %s, links: %d\n", seen, why(rmdir("/n") < 0), st.st_nlink);
}

/* A file past the indirect block, with holes. */
static void large(void) {
    int fd = open("/large", O_RDWR | O_CREAT, 0644);
    long far = 2187l * (12 + 729 + 729 * 5 + 3) + 7;
    printf("far: %d\n", (int)(lseek(fd, far, SEEK_SET) == far && write(fd, "end", 3) == 3));
    lseek(fd, 2187l * (12 + 729) - 2, SEEK_SET);
    write(fd, "edge", 4);
    char buf[5] = "";
    lseek(fd, 2187l * (12 + 729) - 2, SEEK_SET);
    read(fd, buf, 4);
    printf("%s ", buf);
    lseek(fd, far - 1, SEEK_SET);
    read(fd, buf, 4);
    printf("%d %s ", buf[0], buf + 1);
    ftruncate(fd, 2187l * (12 + 729) + 1);
    lseek(fd, 2187l * (12 + 729) - 2, SEEK_SET);
    memset(buf, 0, 5);
    int n = read(fd, buf, 4);
    printf("%d %s\n", n, buf);
    ftruncate(fd, far + 3);
    lseek(fd, far, SEEK_SET);
    n = read(fd, buf, 3);
    printf("after a hole: %d %d\n", n, buf[0]);
    close(fd);
    unlink("/large");
}

/* How long ago, to the nearest 5 seconds: the clock runs meanwhile. */
static int ago(long now, long then) {
    return (int)((now - then + 2) / 5 * 5);
}

static void when(const char *what, const char *path) {
    struct stat st;
    lstat(path, &st);
    long now = time(NULL);
    printf("%s: a%d m%d c%d\n", what, ago(now, st.st_atime), ago(now, st.st_mtime),
           ago(now, st.st_ctime));
}

static void times(void) {
    make("/t", "x");
    struct timespec at[2];
    at[0].tv_sec = time(NULL) - 1000;
    at[0].tv_nsec = 0;
    at[1].tv_sec = time(NULL) - 2000;
    at[1].tv_nsec = 0;
    utimensat(AT_FDCWD, "/t", at, 0);
    when("set", "/t");
    sleep(5);
    when("later", "/t");
    shown("/t", 0);
    when("read", "/t");
    sleep(5);
    shown("/t", 0);
    when("read again", "/t");
    link("/t", "/t2");
    when("linked", "/t");
    sleep(5);
    int fd = open("/t", O_WRONLY | O_APPEND);
    write(fd, "y", 1);
    close(fd);
    when("written", "/t");
    at[0].tv_nsec = UTIME_OMIT;
    utimensat(AT_FDCWD, "/t", at, 0);
    when("one omitted", "/t");
    symlink("/t", "/tl");
    at[0].tv_nsec = 0;
    utimensat(AT_FDCWD, "/tl", at, AT_SYMLINK_NOFOLLOW);
    when("the link", "/tl");
    when("not the file", "/t");
}

int main(void) {
    links();
    names();
    large();
    times();
    return 0;
}
