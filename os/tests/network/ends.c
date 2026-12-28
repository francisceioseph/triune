/* ends.c: one side of what two machines say to each other. The first line of the
   console says which side it is, and what they do. */
#include <arpa/inet.h>
#include <errno.h>
#include <netinet/in.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

#define NAME(a) ((struct sockaddr *)&(a)), sizeof(a)

static struct sockaddr_in at(const char *host, int port) {
    struct sockaddr_in a;
    memset(&a, 0, sizeof a);
    a.sin_family = AF_INET;
    a.sin_port = htons((unsigned short)port);
    a.sin_addr.s_addr = inet_addr(host);
    return a;
}

static void nap(long ms) {
    struct timespec t = { ms / 1000, ms % 1000 * 1000000 };
    nanosleep(&t, NULL);
}

static long now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (long)t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

/* Shows the network once every connection is over, or only remembered: the machine stops
   when this program ends, and with it whatever is still on its way. */
static void show_network(void) {
    static char all[4000];
    for (int tries = 0; tries < 600; tries++) {
        FILE *f = fopen("/dev/network", "r");
        size_t n = fread(all, 1, sizeof all - 1, f);
        fclose(f);
        all[n] = 0;
        if (strstr(all, " last-ack ") == NULL && strstr(all, " fin-wait-1 ") == NULL
            && strstr(all, " fin-wait-2 ") == NULL && strstr(all, " closing ") == NULL)
            break;
        nap(100);
    }
    fputs(all, stdout);
}

/* The stream of a side repeats these, of which there is a prime number, from the
   octet with the number of the side on. */
#define PERIOD 1009
static unsigned char pattern[PERIOD];

static void prepare(void) {
    for (int i = 0; i < PERIOD; i++)
        pattern[i] = (unsigned char)(i * i + 3 * i);
}

static void put(int fd, long total, int side) {
    int at = side;
    while (total > 0) {
        long n = total < PERIOD - at ? total : (long)(PERIOD - at);
        long r = write(fd, pattern + at, (size_t)n);
        if (r < 0) {
            printf("write: %s\n", strerror(errno));
            return;
        }
        total -= r;
        at = (at + (int)r) % PERIOD;
    }
}

/* Reads until the end; says how many there were, and whether they were right. */
static void get(int fd, int side, int slowly) {
    static unsigned char buf[PERIOD];
    long all = 0;
    int wrong = 0, at = side, r;
    while ((r = (int)read(fd, buf, (size_t)(PERIOD - at))) > 0) {
        wrong += memcmp(buf, pattern + at, (size_t)r) != 0;
        at = (at + r) % PERIOD;
        all += r;
        if (slowly)
            nap(100);
    }
    printf("%ld came, %d wrong%s%s\n", all, wrong, r < 0 ? ": " : "", r < 0 ? strerror(errno) : "");
}

static int calls(const char *host, int port) {
    struct sockaddr_in a = at(host, port);
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    long t = now();
    int r = connect(fd, NAME(a));
    printf("connect: %s\n", r < 0 ? strerror(errno) : "ok");
    if (r < 0)
        printf("after %ld s\n", (now() - t + 500) / 1000);
    return fd;
}

static int waits(int port) {
    struct sockaddr_in a = at("0.0.0.0", port);
    socklen_t n = sizeof a;
    int l = socket(AF_INET, SOCK_STREAM, 0);
    if (bind(l, NAME(a)) < 0 || listen(l, 4) < 0)
        printf("listen: %s\n", strerror(errno));
    int fd = accept(l, (struct sockaddr *)&a, &n);
    printf("from %s\n", inet_ntoa(a.sin_addr));
    close(l);
    return fd;
}

int main(void) {
    char line[80];
    char what[20];
    long total = 0;
    prepare();
    fgets(line, sizeof line, stdin);
    int server = strncmp(line, "server ", 7) == 0;
    sscanf(line, "%*s %19s %ld", what, &total);
    if (strcmp(what, "stream") == 0) {
        /* One way, and then the other. */
        int fd = server ? waits(80) : calls("10.0.0.1", 80);
        if (server) {
            get(fd, 1, 0);
            put(fd, total, 0);
        } else {
            put(fd, total, 1);
            shutdown(fd, SHUT_WR);
            get(fd, 0, 0);
        }
        close(fd);
    } else if (strcmp(what, "leaves") == 0) {
        /* The program lets go of what the other side has no room for. */
        int fd = waits(80);
        put(fd, total, 0);
        close(fd);
        nap(3600000);
    } else if (strcmp(what, "slow") == 0) {
        int fd = server ? waits(80) : calls("10.0.0.1", 80);
        if (server) {
            sleep(3);
            get(fd, 1, 1);
        } else {
            put(fd, total, 1);
        }
        close(fd);
    } else if (strcmp(what, "both") == 0) {
        /* Both call the other at once, from the port that the other calls. */
        struct sockaddr_in me = at("0.0.0.0", 90), it = at(server ? "10.0.0.2" : "10.0.0.1", 90);
        int fd = socket(AF_INET, SOCK_STREAM, 0);
        bind(fd, NAME(me));
        while (time(NULL) % 4 != 3)
            nap(1);
        printf("connect: %s\n", connect(fd, NAME(it)) < 0 ? strerror(errno) : "ok");
        put(fd, total, server);
        shutdown(fd, SHUT_WR);
        get(fd, !server, 0);
        close(fd);
    } else if (strcmp(what, "datagrams") == 0) {
        int fd = socket(AF_INET, SOCK_DGRAM, 0);
        struct sockaddr_in a = at(server ? "0.0.0.0" : "10.0.0.1", 53), from;
        socklen_t n = sizeof from;
        char buf[100];
        if (server) {
            bind(fd, NAME(a));
            for (int i = 0; i < 3; i++) {
                int r = (int)recvfrom(fd, buf, sizeof buf, 0, (struct sockaddr *)&from, &n);
                printf("%.*s from %s\n", r, buf, inet_ntoa(from.sin_addr));
                sendto(fd, buf, (size_t)r, 0, NAME(from));
            }
            close(fd);
            nap(1000);
        } else {
            connect(fd, NAME(a));
            for (int i = 0; i < 4; i++) {
                snprintf(buf, sizeof buf, "question %d", i);
                send(fd, buf, strlen(buf), 0);
                struct pollfd p = { fd, POLLIN, 0 };
                poll(&p, 1, 3000);
                int r = (int)recv(fd, buf, sizeof buf, 0);
                printf("%.*s%s\n", r > 0 ? r : 0, buf, r < 0 ? strerror(errno) : "");
                nap(200);
            }
        }
    } else if (strcmp(what, "nobody") == 0) {
        if (!server) {
            calls("10.0.0.1", 80);
            calls("10.0.0.77", 80);
            calls("10.0.1.1", 80);
        }
    } else if (strcmp(what, "gone") == 0) {
        /* The cable breaks in the middle. */
        int fd = server ? waits(80) : calls("10.0.0.1", 80);
        if (server) {
            nap(5000);
            return 0;
        }
        long t = now();
        put(fd, 1000000, 1);
        printf("after %ld s\n", (now() - t + 500) / 1000);
    }
    nap(300);
    show_network();
    return 0;
}
