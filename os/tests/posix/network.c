/* network.c: the sockets of AF_INET inside one machine (ADR-0117): UDP, TCP, echoes, and
   what goes wrong. */
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

static const char *why(int r) {
    return r < 0 ? strerror(errno) : "ok";
}

#define SAY(what) printf("%s: %s\n", #what, why((int)(what)))

static struct sockaddr_in at(const char *host, int port) {
    struct sockaddr_in a;
    memset(&a, 0, sizeof a);
    a.sin_family = AF_INET;
    a.sin_port = htons((unsigned short)port);
    a.sin_addr.s_addr = inet_addr(host);
    return a;
}

static void show(const char *what, const struct sockaddr_in *a) {
    int port = ntohs(a->sin_port);
    printf("%s %s:%s\n", what, inet_ntoa(a->sin_addr), port >= 49152 ? "any" : port == 0 ? "0" : "given");
}

#define NAME(a) ((struct sockaddr *)&(a)), sizeof(a)

static int listener(int port, int most) {
    struct sockaddr_in a = at("0.0.0.0", port);
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (bind(fd, NAME(a)) < 0 || listen(fd, most) < 0)
        printf("listener: %s\n", strerror(errno));
    return fd;
}

static int caller(int port) {
    struct sockaddr_in a = at("127.0.0.1", port);
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (connect(fd, NAME(a)) < 0)
        printf("caller: %s\n", strerror(errno));
    return fd;
}

static void addresses(void) {
    struct in_addr a;
    char s[INET_ADDRSTRLEN];
    printf("%x %x %x\n", htonl(0x01020304), htons(0x0102), ntohl(htonl(0xfedcba98)));
    printf("%d %d %d %d\n", inet_pton(AF_INET, "10.0.0.255", &a), inet_pton(AF_INET, "10.0.0.256", &a),
           inet_pton(AF_INET, "10.0.0", &a), inet_pton(AF_INET, "10.0.0.1 ", &a));
    printf("%s\n", inet_ntop(AF_INET, &a, s, sizeof s));
    printf("%s\n", inet_ntop(AF_INET, &a, s, 9) ? "fits" : "no room");
    printf("%d %x\n", inet_aton("0x7f.1", &a), ntohl(a.s_addr));
    printf("%d %d %d\n", inet_aton("1.2.3.4.5", &a), inet_aton("4294967296", &a), inet_aton("09", &a));
}

static void datagrams(void) {
    puts("- udp");
    int a = socket(AF_INET, SOCK_DGRAM, 0), b = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
    struct sockaddr_in to = at("127.0.0.1", 7000), from;
    socklen_t n = sizeof from;
    char buf[2000];
    SAY(bind(a, NAME(to)));
    SAY(bind(b, NAME(to)));
    SAY(send(b, "x", 1, 0));
    SAY(sendto(b, "hello", 5, 0, NAME(to)));
    SAY(sendto(b, "", 0, 0, NAME(to)));
    SAY(sendto(b, "a longer one", 12, 0, NAME(to)));
    int r = (int)recvfrom(a, buf, sizeof buf, MSG_PEEK, (struct sockaddr *)&from, &n);
    printf("%d %.5s %u\n", r, buf, n);
    show("from", &from);
    printf("%d\n", (int)recvfrom(a, buf, sizeof buf, 0, NULL, NULL));
    printf("%d\n", (int)recv(a, buf, sizeof buf, 0));
    struct iovec v = { buf, 4 };
    struct msghdr m;
    memset(&m, 0, sizeof m);
    m.msg_name = &from;
    m.msg_namelen = sizeof from;
    m.msg_iov = &v;
    m.msg_iovlen = 1;
    printf("%d %.4s", (int)recvmsg(a, &m, 0), buf);
    printf(" %s %u\n", m.msg_flags & MSG_TRUNC ? "cut" : "whole", m.msg_namelen);
    SAY(recv(a, buf, sizeof buf, MSG_DONTWAIT));
    memset(buf, 7, sizeof buf);
    SAY(sendto(b, buf, 1473, 0, NAME(to)));
    SAY(sendto(b, buf, 1472, 0, NAME(to)));
    printf("%d\n", (int)recv(a, buf, sizeof buf, 0));
    /* It takes what it has room for, and loses the rest. */
    int got = 0;
    for (int i = 0; i < 10; i++)
        sendto(b, buf, 1472, 0, NAME(to));
    while (recv(a, buf, sizeof buf, MSG_DONTWAIT) > 0)
        got++;
    printf("%d of 10\n", got);
    /* Nobody at the port: the next call hears it. */
    struct sockaddr_in none = at("127.0.0.1", 7001);
    SAY(connect(b, NAME(none)));
    SAY(send(b, "x", 1, 0));
    SAY(recv(b, buf, 1, 0));
    n = sizeof from;
    SAY(getpeername(b, (struct sockaddr *)&from, &n));
    show("peer", &from);
    SAY(getsockname(b, (struct sockaddr *)&from, &n));
    show("name", &from);
    SAY(getpeername(a, (struct sockaddr *)&from, &n));
    struct sockaddr_in far = at("10.0.0.7", 7000);
    SAY(sendto(a, "x", 1, 0, NAME(far)));
    SAY(sendto(a, "x", 1, 0, (struct sockaddr *)&far, 8));
    SAY(listen(a, 1));
    close(a);
    close(b);
}

static void echo(void) {
    puts("- echo");
    unsigned char q[24], r[64];
    struct sockaddr_in to = at("127.0.0.1", 0);
    int s = socket(AF_INET, SOCK_DGRAM, IPPROTO_ICMP);
    memset(q, 0, sizeof q);
    q[7] = 9;
    SAY(sendto(s, q, sizeof q, 0, NAME(to)));
    q[0] = 8;
    q[23] = 77;
    SAY(sendto(s, q, sizeof q, 0, NAME(to)));
    int n = (int)recv(s, r, sizeof r, 0);
    printf("%d octets: type %d, number %d, last %d\n", n, r[0], r[7], r[23]);
    close(s);
}

static void errors(void) {
    puts("- errors");
    struct sockaddr_in none = at("127.0.0.1", 8001), far = at("10.0.0.7", 80), other = at("1.2.3.4", 80);
    char c;
    SAY(socket(AF_INET, 9, 0));
    SAY(socket(AF_INET, SOCK_STREAM, IPPROTO_UDP));
    SAY(socket(10, SOCK_STREAM, 0));
    int s = socket(AF_INET, SOCK_STREAM, 0);
    SAY(read(s, &c, 1));
    SAY(send(s, "x", 1, MSG_NOSIGNAL));
    SAY(shutdown(s, SHUT_WR));
    SAY(accept(s, NULL, NULL));
    SAY(connect(s, NAME(none)));
    SAY(connect(s, NAME(far)));
    SAY(bind(s, NAME(other)));
    int l = listener(8001, 1);
    SAY(connect(s, NAME(none)));
    SAY(connect(s, NAME(none)));
    int two = socket(AF_INET, SOCK_STREAM, 0);
    SAY(bind(two, NAME(none)));
    SAY(listen(s, 1));
    int on = 1, v = -1;
    socklen_t n = sizeof v;
    SAY(setsockopt(s, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on));
    SAY(getsockopt(s, IPPROTO_TCP, TCP_NODELAY, &v, &n));
    printf("%d\n", v);
    SAY(setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &on, sizeof on));
    SAY(setsockopt(s, SOL_SOCKET, 77, &on, sizeof on));
    SAY(getsockopt(l, SOL_SOCKET, SO_ACCEPTCONN, &v, &n));
    printf("%d\n", v);
    close(two);
    close(s);
    close(l);
}

static void streams(void) {
    puts("- tcp");
    int l = listener(8002, 2);
    fflush(stdout);
    if (fork() == 0) {
        int s = caller(8002);
        char buf[700];
        long sum = 0, all = 0;
        for (int i = 0; i < 40; i++) {
            for (int k = 0; k < (int)sizeof buf; k++)
                buf[k] = (char)(i * 7 + k * 13);
            write(s, buf, sizeof buf);
        }
        shutdown(s, SHUT_WR);
        for (int n; (n = (int)read(s, buf, sizeof buf)) > 0; all += n)
            for (int k = 0; k < n; k++)
                sum += (unsigned char)buf[k];
        printf("client: %ld back, sum %ld\n", all, sum);
        exit(0);
    }
    struct sockaddr_in from;
    socklen_t n = sizeof from;
    int c = accept(l, (struct sockaddr *)&from, &n);
    show("accepted from", &from);
    getsockname(c, (struct sockaddr *)&from, &n);
    show("at", &from);
    char buf[1000];
    long sum = 0, all = 0;
    for (int r; (r = (int)read(c, buf, sizeof buf)) > 0; all += r) {
        for (int k = 0; k < r; k++)
            sum += (unsigned char)buf[k];
        write(c, buf, (size_t)r);
    }
    printf("server: %ld, sum %ld\n", all, sum);
    fflush(stdout);
    close(c);
    wait(NULL);
    close(l);
    /* The port is free at once. */
    l = listener(8002, 1);
    close(l);
}

static void broken(void) {
    puts("- closed by the other side");
    int l = listener(8003, 4);
    char buf[10];
    /* Closed with something unread: the other side hears that it was in vain. */
    int s = caller(8003), c = accept(l, NULL, NULL);
    write(s, "unread", 6);
    close(c);
    SAY(read(s, buf, 1));
    SAY(send(s, "x", 1, MSG_NOSIGNAL));
    close(s);
    /* Closed in peace: its last words first, and then the end. */
    s = caller(8003);
    c = accept(l, NULL, NULL);
    write(c, "bye", 3);
    close(c);
    struct pollfd p = { s, POLLIN | POLLOUT, 0 };
    poll(&p, 1, -1);
    printf("in %d out %d hup %d\n", !!(p.revents & POLLIN), !!(p.revents & POLLOUT),
           !!(p.revents & POLLHUP));
    int first = (int)read(s, buf, 10);
    printf("%d %d\n", first, (int)read(s, buf, 10));
    signal(SIGPIPE, SIG_IGN);
    write(s, "x", 1);
    SAY(write(s, "x", 1));
    SAY(write(s, "x", 1));
    close(s);
    /* Whoever connected and was never accepted. */
    s = caller(8003);
    close(l);
    SAY(read(s, buf, 1));
    close(s);
}

static void without_waiting(void) {
    puts("- without waiting");
    int l = listener(8004, 1);
    fcntl(l, F_SETFL, O_NONBLOCK);
    SAY(accept(l, NULL, NULL));
    int s = caller(8004);
    struct pollfd p = { l, POLLIN, 0 };
    printf("poll %d\n", poll(&p, 1, 0));
    int c = accept4(l, NULL, NULL, SOCK_NONBLOCK);
    static char buf[4000];
    SAY(read(c, buf, 1));
    long all = 0;
    for (int n; (n = (int)write(c, buf, sizeof buf)) > 0; all += n)
        ;
    printf("%s, both rings full: %d\n", strerror(errno), (int)(all == 4 * 2187 * 2));
    p.fd = c;
    p.events = POLLOUT;
    printf("poll %d\n", poll(&p, 1, 0));
    long got = 0;
    while (got < all)
        got += read(s, buf, sizeof buf);
    printf("poll %d\n", poll(&p, 1, 1000));
    /* Descriptors are what a connection of the network cannot carry. */
    close(s);
    close(c);
    close(l);
}

static void find(const char *host, const char *service, int type, int flags) {
    struct addrinfo hints, *list = NULL;
    memset(&hints, 0, sizeof hints);
    hints.ai_socktype = type;
    hints.ai_flags = flags;
    int code = getaddrinfo(host, service, &hints, &list);
    printf("%s %s:", host ? host : "-", service ? service : "-");
    if (code != 0)
        printf(" %s", gai_strerror(code));
    for (struct addrinfo *a = list; a != NULL; a = a->ai_next) {
        struct sockaddr_in *in = (struct sockaddr_in *)a->ai_addr;
        printf(" %d/%d %s:%d", a->ai_socktype, a->ai_protocol, inet_ntoa(in->sin_addr),
               ntohs(in->sin_port));
    }
    puts(list != NULL && list->ai_canonname != NULL ? " named" : "");
    freeaddrinfo(list);
}

static void names(void) {
    char host[30], service[30];
    puts("- names");
    mkdir("/etc", 0755);
    FILE *f = fopen("/etc/hosts", "w");
    fputs("# none\n10.0.0.2 two deux# dos\n\t10.0.0.3\ttwo\nbad three\n10.0.0.4", f);
    fclose(f);
    f = fopen("/etc/services", "w");
    fputs("domain 53/udp\nhttp 80/tcp www\n", f);
    fclose(f);
    find("two", "http", SOCK_STREAM, 0);
    find("DEUX", "www", 0, AI_CANONNAME);
    find("dos", "80", SOCK_STREAM, 0);
    find("three", "80", SOCK_STREAM, 0);
    find("two", "80", SOCK_STREAM, AI_NUMERICHOST);
    find("10.0.0.9", "domain", SOCK_DGRAM, 0);
    find("10.0.0.9", "domain", SOCK_STREAM, 0);
    find("10.0.0.9", "65536", SOCK_STREAM, 0);
    find(NULL, "81", 0, AI_PASSIVE);
    find(NULL, "81", SOCK_DGRAM, 0);
    find(NULL, NULL, 0, 0);
    struct sockaddr_in a = at("10.0.0.3", 80);
    printf("%d", getnameinfo((struct sockaddr *)&a, sizeof a, host, sizeof host, service, sizeof service, 0));
    printf(" %s %s\n", host, service);
    a = at("10.0.0.4", 81);
    printf("%d", getnameinfo((struct sockaddr *)&a, sizeof a, host, sizeof host, service, sizeof service, 0));
    printf(" %s %s\n", host, service);
    printf("%d\n", getnameinfo((struct sockaddr *)&a, sizeof a, host, 8, NULL, 0, NI_NUMERICHOST));
    printf("%d\n", getnameinfo((struct sockaddr *)&a, sizeof a, host, 30, NULL, 0, NI_NAMEREQD));
}

int main(void) {
    names();
    addresses();
    datagrams();
    echo();
    errors();
    streams();
    broken();
    without_waiting();
    fflush(stdout);
    char line[128];
    int fd = open("/dev/network", O_RDONLY);
    int n = (int)read(fd, line, sizeof line);
    line[n > 0 ? n - 1 : 0] = 0;
    *strchr(line, '\n') = 0;
    puts(line);
    SAY(write(fd, "x", 1));
    fd = open("/dev/network", O_WRONLY);
    SAY(write(fd, "address 10.0.0.9/24", 19));
    SAY(write(fd, "address 10.0.0.0/24", 19));
    return 0;
}
