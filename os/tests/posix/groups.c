/* The other groups of a process, and vhangup (ADR-0125). Each line names a check and
   what it gave. */
#include <errno.h>
#include <fcntl.h>
#include <grp.h>
#include <limits.h>
#include <poll.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void show(const char *what, long r) {
    printf("%s: %s\n", what, r < 0 ? strerror(errno) : "ok");
}

static void list(void) {
    gid_t got[NGROUPS_MAX];
    int n = getgroups(NGROUPS_MAX, got);
    printf("groups:");
    for (int i = 0; i < n; i++)
        printf(" %u", got[i]);
    printf("\n");
}

static int opens(const char *path) {
    int fd = open(path, O_RDONLY);
    if (fd < 0)
        return -1;
    return close(fd);
}

static void a_file(const char *path, gid_t gid, int mode) {
    close(open(path, O_WRONLY | O_CREAT, 0600));
    chown(path, 0, gid);
    chmod(path, mode);
}

static void as_user(void) {
    struct stat st;
    gid_t one = 0;
    list();
    printf("getgroups(0): %d\n", getgroups(0, NULL));
    show("getgroups(1)", getgroups(1, &one));
    show("getgroups to nowhere", getgroups(5, (gid_t *)4));
    show("read as group 50", opens("/tmp/fifty"));
    show("read as group 4294967294", opens("/tmp/last"));
    show("read as group 60", opens("/tmp/sixty"));
    show("access as group 50", access("/tmp/fifty", R_OK));
    close(open("/tmp/mine", O_WRONLY | O_CREAT, 0600));
    show("give to group 50", chown("/tmp/mine", (uid_t)-1, 50));
    show("give to group 60", chown("/tmp/mine", (uid_t)-1, 60));
    show("set-group-ID of group 50", chmod("/tmp/mine", 02700));
    stat("/tmp/mine", &st);
    printf("%o %u\n", st.st_mode, st.st_gid);
    show("setgroups", setgroups(0, NULL));
    show("initgroups", initgroups("me", 1000));
    show("vhangup", vhangup());
    int status;
    fflush(stdout);
    if (fork() == 0) {
        list();
        fflush(stdout);
        _exit(0);
    }
    wait(&status);
}

int main(void) {
    gid_t many[NGROUPS_MAX + 1];
    int status, n;
    char c;
    mkdir("/etc", 0755);
    mkdir("/tmp", 0777);
    chmod("/tmp", 01777);
    FILE *f = fopen("/etc/group", "w");
    fputs("root::0:\nme::1000:me\nfifty::50:other,me\nsixty::60:meme\nlast::4294967294:me\n", f);
    fclose(f);
    a_file("/tmp/fifty", 50, 0640);
    a_file("/tmp/sixty", 60, 0640);
    a_file("/tmp/last", 4294967294u, 0640);
    list();
    for (int i = 0; i <= NGROUPS_MAX; i++)
        many[i] = 100 + i;
    show("27 groups", setgroups(NGROUPS_MAX, many));
    show("28 groups", setgroups(NGROUPS_MAX + 1, many));
    printf("getgroups(0): %d\n", getgroups(0, NULL));
    show("setgroups from nowhere", setgroups(2, (gid_t *)4));
    n = 2;
    printf("getgrouplist: %d", getgrouplist("me", 1000, many, &n));
    printf(" of %d\n", n);
    show("initgroups", initgroups("me", 1000));
    fflush(stdout);
    if (fork() == 0) {
        setgid(1000);
        setuid(1000);
        as_user();
        fflush(stdout);
        _exit(0);
    }
    wait(&status);

    /* One waits for the console, and one has it open: neither gets what comes next. */
    int ready[2];
    pipe(ready);
    int root = open("/dev/console", O_RDWR | O_NOCTTY);
    for (int i = 0; i < 2; i++) {
        fflush(stdout);
        if (fork() == 0) {
            setuid(1000);
            int fd = open("/dev/console", O_RDWR | O_NOCTTY);
            write(ready[1], "x", 1);
            struct pollfd p;
            p.fd = fd;
            p.events = POLLIN;
            if (i == 1)
                sleep(1);
            long r = read(fd, &c, 1);
            show(i == 0 ? "a read that waits" : "a read after", r);
            show("a write", write(fd, "no\n", 3));
            p.revents = 0;
            poll(&p, 1, -1);
            printf("poll: %d\n", p.revents == POLLHUP);
            fd = open("/dev/console", O_WRONLY | O_NOCTTY);
            show("opened again", write(fd, "", 0));
            fflush(stdout);
            _exit(0);
        }
        read(ready[0], &c, 1);
    }
    struct timespec t = { 0, 300000000 };
    nanosleep(&t, NULL);
    show("vhangup", vhangup());
    fflush(stdout);
    while (wait(&status) > 0) {
    }
    show("what root opened", write(root, "", 0));
    return 0;
}
