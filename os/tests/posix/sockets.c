/* sockets.c: local sockets (ADR-0098). */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void say(const char *what, long r) {
    if (r < 0)
        printf("%s: %s\n", what, strerror(errno));
    else
        printf("%s: %ld\n", what, r);
    fflush(stdout);
}

static struct sockaddr_un at(const char *path) {
    struct sockaddr_un a = { .sun_family = AF_UNIX };
    strncpy(a.sun_path, path, sizeof a.sun_path);
    return a;
}

static int join(const char *path, int flags) {
    struct sockaddr_un a = at(path);
    int fd = socket(AF_UNIX, SOCK_STREAM | flags, 0);
    if (connect(fd, (struct sockaddr *)&a, sizeof a) < 0) {
        int e = errno;
        close(fd);
        errno = e;
        return -1;
    }
    return fd;
}

static int serve(const char *path, int backlog) {
    struct sockaddr_un a = at(path);
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (bind(fd, (struct sockaddr *)&a, sizeof a) < 0 || listen(fd, backlog) < 0)
        say("serve", -1);
    return fd;
}

static ssize_t pass(int fd, const char *text, const int *fds, int n) {
    union {
        struct cmsghdr header;
        char room[CMSG_SPACE(9 * sizeof(int))];
    } control;
    struct iovec iov = { (void *)text, strlen(text) };
    struct msghdr m = { .msg_iov = &iov, .msg_iovlen = 1, .msg_control = &control,
                        .msg_controllen = CMSG_SPACE((size_t)n * sizeof(int)) };
    struct cmsghdr *c = CMSG_FIRSTHDR(&m);
    c->cmsg_len = CMSG_LEN((size_t)n * sizeof(int));
    c->cmsg_level = SOL_SOCKET;
    c->cmsg_type = SCM_RIGHTS;
    memcpy(CMSG_DATA(c), fds, (size_t)n * sizeof(int));
    return sendmsg(fd, &m, MSG_NOSIGNAL);
}

/* Takes a message, writes it, and gives how many descriptors came in fds. */
static int take(int fd, int *fds, int room, int flags) {
    union {
        struct cmsghdr header;
        char room[CMSG_SPACE(8 * sizeof(int))];
    } control;
    char a[3], b[60];
    struct iovec iov[2] = { { a, sizeof a }, { b, sizeof b } };
    struct msghdr m = { .msg_iov = iov, .msg_iovlen = 2, .msg_control = &control,
                        .msg_controllen = room > 0 ? CMSG_LEN((size_t)room * sizeof(int)) : 0 };
    ssize_t n = recvmsg(fd, &m, flags);
    if (n < 0) {
        say("take", n);
        return 0;
    }
    int first = n < 3 ? (int)n : 3;
    struct cmsghdr *c = CMSG_FIRSTHDR(&m);
    int count = c ? (int)((c->cmsg_len - CMSG_LEN(0)) / sizeof(int)) : 0;
    if (c)
        memcpy(fds, CMSG_DATA(c), (size_t)count * sizeof(int));
    printf("%.*s%.*s, with %d%s\n", first, a, (int)n - first, b, count,
           m.msg_flags & MSG_CTRUNC ? " and some lost" : "");
    return count;
}

static short look(int fd) {
    struct pollfd p = { fd, POLLIN | POLLOUT, 0 };
    poll(&p, 1, 0);
    return p.revents;
}

static int open_files(void) {
    int n = 0;
    for (int fd = 0; fd < 32; fd++)
        n += fcntl(fd, F_GETFD) >= 0;
    return n;
}

static void pairs(void) {
    int s[2];
    char buf[100];
    struct stat st;
    say("a pair", socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, s));
    printf("closed by exec: %d\n", fcntl(s[0], F_GETFD) == FD_CLOEXEC);
    fstat(s[0], &st);
    printf("a socket: %d\n", S_ISSOCK(st.st_mode));
    say("lseek", lseek(s[0], 0, SEEK_SET));
    printf("at first: %d\n", look(s[0]));
    say("write", write(s[0], "ping", 4));
    say("the other way", write(s[1], "pong!", 5));
    printf("then: %d\n", look(s[0]));
    say("peek", recv(s[1], buf, 2, MSG_PEEK));
    say("read", read(s[1], buf, sizeof buf));
    printf("%.4s\n", buf);
    say("nothing more", recv(s[1], buf, sizeof buf, MSG_DONTWAIT));
    say("read", read(s[0], buf, sizeof buf));
    say("half closed", shutdown(s[0], SHUT_WR));
    say("the end", read(s[1], buf, sizeof buf));
    say("still the other way", write(s[1], "x", 1));
    say("which comes", read(s[0], buf, 1));
    say("not this way", send(s[0], "x", 1, MSG_NOSIGNAL));
    printf("half: %d\n", look(s[1]));
    close(s[1]);
    printf("over: %d\n", look(s[0]));
    say("the end", read(s[0], buf, 1));
    close(s[0]);

    /* All of a long message, though the pipe holds less. */
    socketpair(AF_UNIX, SOCK_STREAM, 0, s);
    if (fork() == 0) {
        char *big = malloc(20000);
        close(s[0]);
        for (int i = 0; i < 20000; i++)
            big[i] = (char)(i % 251);
        _exit(write(s[1], big, 20000) != 20000);
    }
    close(s[1]);
    char *big = malloc(20001);
    ssize_t n = recv(s[0], big, 20000, MSG_WAITALL);
    int right = 1;
    for (int i = 0; i < 20000; i++)
        right = right && (unsigned char)big[i] == i % 251;
    printf("long: %ld, %d, then %ld\n", (long)n, right, (long)read(s[0], big, 1));
    wait(NULL);
    close(s[0]);
    free(big);
}

static void names(void) {
    struct sockaddr_un a = at("/tmp/s");
    struct stat st;
    socklen_t n;
    char buf[100];
    int s = serve("/tmp/s", 2);
    stat("/tmp/s", &st);
    printf("its name: %d, mode %o\n", S_ISSOCK(st.st_mode), (int)(st.st_mode & 07777));
    chmod("/tmp/s", 0777);
    say("open", open("/tmp/s", O_RDWR));
    int again = socket(AF_UNIX, SOCK_STREAM, 0);
    say("the name again", bind(again, (struct sockaddr *)&a, sizeof a));
    close(again);
    printf("nobody: %d\n", look(s));

    /* The first two get in before anyone accepts them, and a third does not. */
    int c1 = join("/tmp/s", 0);
    int c2 = join("/tmp/s", 0);
    say("no room", join("/tmp/s", SOCK_NONBLOCK));
    printf("somebody: %d\n", look(s));
    say("sent early", write(c1, "early", 5));
    n = sizeof a;
    int t1 = accept4(s, (struct sockaddr *)&a, &n, SOCK_CLOEXEC);
    printf("accepted: %d, an address of %u, cloexec %d\n", t1 >= 0, n, fcntl(t1, F_GETFD));
    say("read", read(t1, buf, sizeof buf));
    n = sizeof a;
    getpeername(c1, (struct sockaddr *)&a, &n);
    printf("the other side: %s, %u\n", a.sun_path, n);
    n = sizeof a;
    getsockname(t1, (struct sockaddr *)&a, &n);
    printf("this side: %s, %u\n", a.sun_path, n);

    /* One waits for room until the second is accepted. */
    pid_t pid = fork();
    if (pid == 0) {
        setgid(5);
        setuid(7);
        int waiting = join("/tmp/s", 0);
        int c4 = join("/tmp/s", 0);
        write(waiting, "waited", 6);
        write(c4, "too", 3);
        pause();
    }
    sleep(1);
    int t2 = accept(s, NULL, NULL);
    int t3 = accept(s, NULL, NULL);
    struct ucred who;
    n = sizeof who;
    getsockopt(t3, SOL_SOCKET, SO_PEERCRED, &who, &n);
    printf("who: %d %d %d\n", who.pid == pid, (int)who.uid, (int)who.gid);
    say("read", read(t3, buf, sizeof buf));
    int t4 = accept(s, NULL, NULL);
    say("read", read(t4, buf, sizeof buf));
    kill(pid, SIGKILL);
    waitpid(pid, NULL, 0);
    say("the end of the killed", read(t4, buf, sizeof buf));
    n = sizeof who;
    getsockopt(c2, SOL_SOCKET, SO_PEERCRED, &who, &n);
    printf("the server: %d %d\n", who.pid == getpid(), (int)who.uid);

    /* One that nobody accepted sees the end when the server goes. */
    int c5 = join("/tmp/s", 0);
    fcntl(s, F_SETFL, O_NONBLOCK);
    close(accept(s, NULL, NULL));
    say("nobody left", accept(s, NULL, NULL));
    int c6 = join("/tmp/s", 0);
    close(s);
    say("closed", read(c5, buf, 1));
    say("never accepted", read(c6, buf, 1));
    say("refused", join("/tmp/s", 0));
    unlink("/tmp/s");
    say("no such name", join("/tmp/s", 0));
    say("not a socket", join("/dev/null", 0));
    int all[] = { c1, c2, c5, c6, t1, t2, t3, t4 };
    for (int i = 0; i < 8; i++)
        close(all[i]);
    printf("open: %d\n", open_files());
}

static void permissions(void) {
    int s = serve("/tmp/p", 1);
    chmod("/tmp/p", 0600);
    if (fork() == 0) {
        setuid(7);
        say("of another user", join("/tmp/p", 0));
        _exit(0);
    }
    wait(NULL);
    close(s);
    unlink("/tmp/p");
}

static void rights(void) {
    int s[2], got[8];
    char buf[100];
    socketpair(AF_UNIX, SOCK_STREAM, 0, s);
    int file = open("/tmp/f", O_RDWR | O_CREAT | O_TRUNC, 0644);
    int ends[2];
    write(file, "from a file", 11);
    pipe(ends);
    if (fork() == 0) {
        int both[2] = { file, ends[1] };
        close(s[0]);
        send(s[1], "plain ", 6, 0);
        pass(s[1], "two", both, 2);
        send(s[1], " more", 5, 0);
        pass(s[1], "one", &file, 1);
        _exit(0);
    }
    wait(NULL);
    close(s[1]);
    close(file);
    close(ends[1]);
    /* A message with descriptors is not read with what is before it. */
    take(s[0], got, 8, 0);
    if (take(s[0], got, 8, MSG_CMSG_CLOEXEC) == 2) {
        lseek(got[0], 5, SEEK_SET);
        ssize_t n = read(got[0], buf, sizeof buf);
        printf("%.*s, cloexec %d\n", (int)n, buf, fcntl(got[0], F_GETFD));
        write(got[1], "through a pipe", 14);
        close(got[0]);
        close(got[1]);
        n = read(ends[0], buf, sizeof buf);
        printf("%.*s\n", (int)n, buf);
        say("its end", read(ends[0], buf, 1));
        close(ends[0]);
    }
    take(s[0], got, 0, 0);
    close(s[0]);

    /* What nobody took is closed with the socket, or by a plain read. */
    pipe(ends);
    socketpair(AF_UNIX, SOCK_STREAM, 0, s);
    pass(s[0], "a", &ends[1], 1);
    pass(s[0], "b", &ends[1], 1);
    close(ends[1]);
    say("a plain read", read(s[1], buf, 10));
    fcntl(ends[0], F_SETFL, O_NONBLOCK);
    say("one is on its way", read(ends[0], buf, 1));
    close(s[1]);
    say("none", read(ends[0], buf, 1));
    say("to nobody", pass(s[0], "c", &ends[0], 1));
    close(s[0]);
    close(ends[0]);

    socketpair(AF_UNIX, SOCK_STREAM, 0, s);
    say("a socket", pass(s[0], "x", s, 1));
    int none = 31;
    say("no descriptor", pass(s[0], "x", &none, 1));
    say("no octets", pass(s[0], "", s, 0));
    int many[9] = { 0, 1, 2, 0, 1, 2, 0, 1, 2 };
    say("nine", pass(s[0], "x", many, 9));
    say("eight", pass(s[0], "x", many, 8));
    int here = open_files();
    int came = take(s[1], got, 3, 0);
    printf("open: %d more\n", open_files() - here);
    for (int i = 0; i < came; i++)
        close(got[i]);
    fcntl(s[0], F_SETFL, O_NONBLOCK);
    int sent = 0;
    while (pass(s[0], "x", many, 1) == 1)
        sent++;
    printf("%d on their way: ", sent);
    say("more", -1);
    close(s[0]);
    close(s[1]);

    /* Memory that two programs share, by a file without a name. */
    socketpair(AF_UNIX, SOCK_STREAM, 0, s);
    if (fork() == 0) {
        int m = open("/tmp/m", O_RDWR | O_CREAT, 0600);
        unlink("/tmp/m");
        ftruncate(m, 2187);
        int *p = mmap(NULL, 2187, PROT_READ | PROT_WRITE, MAP_SHARED, m, 0);
        pass(s[1], "memory", &m, 1);
        read(s[1], buf, 1);
        p[7] *= 2;
        _exit(0);
    }
    if (take(s[0], got, 1, 0) == 1) {
        int *p = mmap(NULL, 2187, PROT_READ | PROT_WRITE, MAP_SHARED, got[0], 0);
        p[7] = 21;
        write(s[0], "x", 1);
        wait(NULL);
        printf("both wrote: %d\n", p[7]);
        munmap(p, 2187);
        close(got[0]);
    }
    close(s[0]);
    close(s[1]);
    printf("open: %d\n", open_files());
}

static void wrong(void) {
    struct sockaddr_un a = at("/tmp/x");
    int s = socket(AF_UNIX, SOCK_STREAM, 0);
    char buf[4];
    int on = 1;
    say("a family", socket(10, SOCK_STREAM, 0));
    say("a type", socket(AF_UNIX, SOCK_DGRAM, 0));
    say("a protocol", socket(AF_UNIX, SOCK_STREAM, 6));
    say("on a file", listen(0, 1));
    say("no name", listen(s, 1));
    say("no connection", read(s, buf, 4));
    say("nor to write", write(s, buf, 4));
    say("nor to shut", shutdown(s, SHUT_RD));
    say("short", bind(s, (struct sockaddr *)&a, 2));
    a.sun_family = 2;
    say("a strange name", bind(s, (struct sockaddr *)&a, sizeof a));
    say("an option", setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &on, sizeof on));
    say("another", setsockopt(s, SOL_SOCKET, 77, &on, sizeof on));
    close(s);
    printf("open: %d\n", open_files());
}

int main(void) {
    signal(SIGPIPE, SIG_IGN);
    mkdir("/tmp", 0777);
    chmod("/tmp", 0777);
    pairs();
    names();
    permissions();
    rights();
    wrong();
    return 0;
}
