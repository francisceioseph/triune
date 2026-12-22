/* Owners, groups and modes (ADR-0086): what user 1000 may do with files of
   root and its own, the umask, sticky and set-ID bits, and signals. Each line
   names a check and what it gave. */
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void show(const char *what, long r) {
    printf("%s: %s\n", what, r < 0 ? strerror(errno) : "ok");
}

static void mode_of(const char *path) {
    struct stat st;
    if (lstat(path, &st) < 0)
        printf("%s: %s\n", path, strerror(errno));
    else
        printf("%s: %o %u:%u\n", path, st.st_mode, st.st_uid, st.st_gid);
}

static int make(const char *path, int mode) {
    int fd = open(path, O_WRONLY | O_CREAT | O_EXCL, mode);
    if (fd < 0)
        return -1;
    write(fd, "x", 1);
    return close(fd);
}

static int opens(const char *path, int flags) {
    int fd = open(path, flags);
    if (fd < 0)
        return -1;
    return close(fd);
}

/* Runs the file at path in a child, which gives why it cannot. */
static int runs(const char *path) {
    int status;
    fflush(stdout);
    if (fork() == 0) {
        char *argv[2];
        argv[0] = (char *)path;
        argv[1] = NULL;
        execv(path, argv);
        _exit(errno);
    }
    wait(&status);
    errno = WEXITSTATUS(status);
    return errno == 0 ? 0 : -1;
}

/* Runs f as user 1000 and group 1000 in a child. */
static int as_me(void (*f)(void)) {
    int status;
    fflush(stdout);
    if (fork() == 0) {
        setgid(1000);
        setuid(1000);
        f();
        fflush(stdout);
        _exit(0);
    }
    wait(&status);
    return status;
}

static void files(void) {
    show("read 0644", opens("/r644", O_RDONLY));
    show("write 0644", opens("/r644", O_WRONLY));
    show("read 0600", opens("/r600", O_RDONLY));
    show("empty 0600", truncate("/r600", 0));
    show("0604 as the group", opens("/g604", O_RDONLY));
    show("create in /", make("/new", 0644));
    show("open what is there, with O_CREAT", close(open("/r644", O_RDONLY | O_CREAT, 0644)));
    show("remove from /", unlink("/r644"));
    show("rename in /", rename("/r644", "/other"));
    show("link in /", link("/r644", "/other"));
    show("symlink in /", symlink("/r644", "/other"));
    show("mkdir in /", mkdir("/other", 0755));
    show("chmod", chmod("/r644", 0777));
    show("chown", chown("/r644", 1000, 1000));
    show("times", utimensat(AT_FDCWD, "/r644", NULL, 0));
    show("through 0700", access("/d700/f", F_OK));
    show("chdir 0700", chdir("/d700"));
    show("list 0711", opens("/d711", O_RDONLY));
    show("through 0711", opens("/d711/f", O_RDONLY));
    show("chdir 0711", chdir("/d711"));
    chdir("/");
    show("access read", access("/r644", R_OK));
    show("access write", access("/r644", W_OK));
    show("run without x", runs("/r644"));

    show("mine", make("/tmp/mine", 0666));
    mode_of("/tmp/mine");
    show("remove another's in /tmp", unlink("/tmp/roots"));
    show("rename another's in /tmp", rename("/tmp/roots", "/tmp/x"));
    show("replace another's in /tmp", rename("/tmp/mine", "/tmp/roots"));
    show("rename mine in /tmp", rename("/tmp/mine", "/tmp/m2"));
    show("give mine away", chown("/tmp/m2", 0, -1));
    show("give mine to my group", chown("/tmp/m2", -1, 1000));
    show("give mine to another group", chown("/tmp/m2", -1, 0));
    show("chmod mine", chmod("/tmp/m2", 0));
    show("read mine of mode 0", opens("/tmp/m2", O_RDONLY));
    show("a mode without write, for a new file", make("/tmp/ro", 0444));
    mode_of("/tmp/ro");
    umask(077);
    make("/tmp/private", 0666);
    mkdir("/tmp/dir", 0777);
    mode_of("/tmp/private");
    mode_of("/tmp/dir");
    symlink("x", "/tmp/link");
    mode_of("/tmp/link");
    make("/set/f", 0666);
    mkdir("/set/d", 0777);
    mode_of("/set/f");
    mode_of("/set/d");
}

static void ids(void) {
    show("setuid 0", setuid(0));
    show("setgid 0", setgid(0));
    show("setuid 1000", setuid(1000));
    show("seteuid 7", seteuid(7));
    show("setreuid -1 -1", setreuid(-1, -1));
    show("kill 1", kill(1, 0));
    show("kill the parent", kill(getppid(), SIGTERM));
    show("kill -1", kill(-1, 0));
    show("kill myself", kill(getpid(), 0));
}

/* This program with set-ID bits: /suid is a copy of it. */
static void set_id(void) {
    char *argv[3];
    argv[0] = "suid";
    argv[1] = "who";
    argv[2] = NULL;
    execv("/suid", argv);
    show("exec /suid", -1);
}

static int who(void) {
    printf("real %u:%u, effective %u:%u\n", getuid(), getgid(), geteuid(), getegid());
    show("opens the file of its owner", opens("/r600", O_RDONLY));
    show("access asks for the real user", access("/r600", R_OK));
    show("drops to the real user", seteuid(getuid()));
    show("no longer opens it", opens("/r600", O_RDONLY));
    show("comes back", seteuid(0));
    show("gives it up", setuid(getuid()));
    printf("real %u, effective %u\n", getuid(), geteuid());
    show("and is still root behind", seteuid(0));
    return 0;
}

static void writes_set_id(void) {
    int fd = open("/mysuid", O_WRONLY);
    write(fd, "y", 1);
    close(fd);
    mode_of("/mysuid");
}

static void empties_set_id(void) {
    opens("/mysuid", O_WRONLY | O_TRUNC);
    mode_of("/mysuid");
}

static int copy(const char *from, const char *to) {
    static char block[2187];
    int in = open(from, O_RDONLY);
    int out = open(to, O_WRONLY | O_CREAT, 0755);
    long n;
    while ((n = read(in, block, sizeof block)) > 0) {
        if (write(out, block, (size_t)n) != n)
            return -1;
    }
    close(in);
    return close(out);
}

int main(int argc, char **argv) {
    if (argc > 1)
        return who();
    make("/r644", 0644);
    make("/r600", 0600);
    make("/g604", 0604);
    chown("/g604", 0, 1000);
    mkdir("/d700", 0700);
    make("/d700/f", 0644);
    mkdir("/d711", 0711);
    make("/d711/f", 0644);
    mkdir("/tmp", 0777);
    chmod("/tmp", 01777);
    make("/tmp/roots", 0666);
    mkdir("/set", 0777);
    chown("/set", 0, 50);
    chmod("/set", 02777);
    mode_of("/tmp");
    mode_of("/set");
    show("root reads mode 0", chmod("/d700/f", 0) + opens("/d700/f", O_RDONLY));
    show("root runs mode 0644", runs("/r644"));

    as_me(files);
    as_me(ids);

    show("copy", copy("/bin/sh", "/suid"));
    chmod("/suid", 06755);
    mode_of("/suid");
    as_me(set_id);
    chown("/suid", 7, 8);
    mode_of("/suid");
    chmod("/suid", 04755);
    as_me(set_id);

    make("/mysuid", 0755);
    chown("/mysuid", 1000, 1000);
    chmod("/mysuid", 06755);
    as_me(writes_set_id);
    chmod("/mysuid", 06755);
    as_me(empties_set_id);
    return 0;
}
