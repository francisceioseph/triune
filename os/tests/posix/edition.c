/* edition.c: calls that the edition of 2024 of POSIX has and that came with os-test
   (ADR-0126): locks on parts of files, fifos, places given to reads and writes, waitid,
   clocks, and descriptors that fork does not hand on. Each line ends with 1. */
#include <errno.h>
#include <fcntl.h>
#include <ifaddrs.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void say(const char *what, int good) {
    printf("%s: %d\n", what, good);
    fflush(stdout);
}

static int lock(int fd, int how, int type, long start, long n) {
    struct flock l = { .l_type = (short)type, .l_whence = SEEK_SET, .l_start = start, .l_len = n };
    return fcntl(fd, how, &l);
}

/* What the other process says of a lock that this one has. */
static int other(int fd, int type, long start, long n) {
    pid_t pid = fork();
    if (pid == 0)
        _exit(lock(fd, F_SETLK, type, start, n) == 0 ? 0 : errno);
    int status;
    waitpid(pid, &status, 0);
    return WEXITSTATUS(status);
}

static void locks(void) {
    int fd = open("/tmp/f", O_RDWR | O_CREAT, 0600);
    write(fd, "0123456789", 10);
    say("an exclusive lock", lock(fd, F_SETLK, F_WRLCK, 2, 4) == 0);
    say("is in the way", other(fd, F_RDLCK, 5, 1) == EAGAIN);
    say("but not beside it", other(fd, F_WRLCK, 6, 0) == 0);
    say("a part is given back", lock(fd, F_SETLK, F_UNLCK, 3, 1) == 0
        && other(fd, F_WRLCK, 3, 1) == 0 && other(fd, F_WRLCK, 2, 1) == EAGAIN
        && other(fd, F_WRLCK, 4, 1) == EAGAIN);
    say("shared ones do not mind", lock(fd, F_SETLK, F_RDLCK, 0, 0) == 0
        && other(fd, F_RDLCK, 0, 0) == 0 && other(fd, F_WRLCK, 9, 1) == EAGAIN);
    struct flock l = { .l_type = F_WRLCK, .l_whence = SEEK_SET };
    pid_t me = getpid(), pid = fork();
    if (pid == 0)
        _exit(fcntl(fd, F_GETLK, &l) == 0 && l.l_type == F_RDLCK && l.l_pid == me);
    int status;
    waitpid(pid, &status, 0);
    say("who has it", WEXITSTATUS(status));
    /* Any descriptor of the file that the process closes takes them away. */
    close(open("/tmp/f", O_RDONLY));
    say("gone with a close", other(fd, F_WRLCK, 0, 0) == 0);
    /* Two that wait for each other: the second one hears it. */
    int ready[2];
    pipe(ready);
    lock(fd, F_SETLK, F_WRLCK, 0, 1);
    pid = fork();
    if (pid == 0) {
        lock(fd, F_SETLK, F_WRLCK, 1, 1);
        write(ready[1], "x", 1);
        _exit(lock(fd, F_SETLKW, F_WRLCK, 0, 1) == 0);
    }
    char c;
    read(ready[0], &c, 1);
    usleep(100000);
    say("a circle", lock(fd, F_SETLKW, F_WRLCK, 1, 1) == -1 && errno == EDEADLK);
    lock(fd, F_SETLK, F_UNLCK, 0, 1);
    waitpid(pid, &status, 0);
    say("the other goes on", WEXITSTATUS(status));
    /* Those of an open file stay with it, and hold against the same process. */
    int two = open("/tmp/f", O_RDWR);
    say("of an open file", lock(fd, F_OFD_SETLK, F_WRLCK, 0, 0) == 0
        && lock(two, F_OFD_SETLK, F_WRLCK, 0, 0) == -1 && errno == EAGAIN);
    close(fd);
    say("gone with it", lock(two, F_OFD_SETLK, F_WRLCK, 0, 0) == 0);
    close(two);
}

static void fifos(void) {
    struct stat st;
    say("mkfifo", mkfifo("/tmp/p", 0640) == 0 && stat("/tmp/p", &st) == 0 && S_ISFIFO(st.st_mode)
        && (st.st_mode & 07777) == 0640);
    say("nobody reads", open("/tmp/p", O_WRONLY | O_NONBLOCK) == -1 && errno == ENXIO);
    pid_t pid = fork();
    if (pid == 0) {
        usleep(50000);
        int out = open("/tmp/p", O_WRONLY);
        _exit(write(out, "hello", 5) == 5);
    }
    char text[9] = "";
    int in = open("/tmp/p", O_RDONLY), status;
    say("they meet", read(in, text, 5) == 5 && strcmp(text, "hello") == 0);
    waitpid(pid, &status, 0);
    say("the end", WEXITSTATUS(status) && read(in, text, 5) == 0);
    say("no places", lseek(in, 0, SEEK_CUR) == -1 && errno == ESPIPE);
    close(in);
}

static void places(void) {
    int fd = open("/tmp/f", O_RDWR);
    char text[5] = "";
    lseek(fd, 1, SEEK_SET);
    say("pwrite", pwrite(fd, "ab", 2, 4) == 2);
    say("pread", pread(fd, text, 4, 3) == 4 && strcmp(text, "3ab6") == 0);
    say("the place stays", lseek(fd, 0, SEEK_CUR) == 1);
    close(fd);
}

/* Four processes write 60 lines each through fd, or through one of their own. Returns
   whether every line came whole. */
static int together(int own) {
    const char *path = own ? "/tmp/own" : "/tmp/one";
    int flags = O_WRONLY | O_CREAT | (own ? O_APPEND : 0), fd = open(path, flags, 0600);
    for (int i = 0; i < 4; i++) {
        if (fork() == 0) {
            if (own)
                fd = open(path, flags);
            char line[41];
            memset(line, 'a' + i, 39);
            line[39] = '\n';
            for (int j = 0; j < 60; j++) {
                write(fd, line, 40);
                if (j % 20 == i)
                    fsync(fd);
            }
            _exit(0);
        }
    }
    while (wait(NULL) > 0)
        ;
    close(fd);
    int of[4] = {0, 0, 0, 0}, in = open(path, O_RDONLY);
    char line[40], want[39];
    while (read(in, line, 40) == 40 && line[0] >= 'a' && line[0] <= 'd') {
        memset(want, line[0], 39);
        of[line[0] - 'a'] += memcmp(line, want, 39) == 0 && line[39] == '\n';
    }
    close(in);
    return of[0] == 60 && of[1] == 60 && of[2] == 60 && of[3] == 60;
}

static void rest(void) {
    pid_t pid = fork();
    if (pid == 0)
        _exit(300);
    siginfo_t info;
    say("waitid", waitid(P_PID, (id_t)pid, &info, WEXITED | WNOWAIT) == 0 && info.si_pid == pid
        && info.si_code == CLD_EXITED && info.si_status % 256 == 44);
    say("it was left", waitpid(pid, NULL, 0) == pid);
    int fd = open("/tmp/f", O_RDONLY | O_CLOFORK), status;
    pid = fork();
    if (pid == 0)
        _exit(fcntl(fd, F_GETFD) == -1 && errno == EBADF);
    waitpid(pid, &status, 0);
    say("not for a child", WEXITSTATUS(status) && fcntl(fd, F_GETFD) == FD_CLOFORK);
    close(fd);
    struct timespec t = { .tv_sec = 2000000000, .tv_nsec = 500000000 }, now;
    say("clock_settime", clock_settime(CLOCK_REALTIME, &t) == 0
        && clock_gettime(CLOCK_REALTIME, &now) == 0 && now.tv_sec == 2000000000
        && now.tv_nsec >= 500000000 && now.tv_nsec < 600000000);
    say("clock_getres", clock_getres(CLOCK_MONOTONIC, &t) == 0 && t.tv_sec == 0 && t.tv_nsec > 0);
    struct statvfs before, after;
    statvfs("/", &before);
    fd = open("/tmp/big", O_WRONLY | O_CREAT, 0600);
    static char block[8192];
    for (int i = 0; i < 4; i++)
        write(fd, block, sizeof block);
    fstatvfs(fd, &after);
    close(fd);
    say("statvfs", before.f_blocks == after.f_blocks && before.f_bfree > after.f_bfree
        && before.f_ffree == after.f_ffree + 1);
    say("dup2 far away", dup2(1, 80) == 80 && dup2(1, 81) == -1 && errno == EBADF);
    struct ifaddrs *all;
    say("getifaddrs", getifaddrs(&all) == 0 && strcmp(all->ifa_name, "lo") == 0);
    freeifaddrs(all);
    char line[40];
    snprintf(line, sizeof line, "%2$s %1$*3$d %2$.1s", 7, "ab", 3);
    say("printf with numbers", strcmp(line, "ab   7 a") == 0);
    say("setresuid", setresuid(5, 6, 7) == 0 && getuid() == 5 && geteuid() == 6
        && setresuid(-1, 7, -1) == 0 && setresuid(8, -1, -1) == -1 && errno == EPERM);
}

int main(void) {
    mkdir("/tmp", 0777);
    locks();
    fifos();
    places();
    say("four write to one open file", together(0));
    say("four add to a file", together(1));
    rest();
    return 0;
}
