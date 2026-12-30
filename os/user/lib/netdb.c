/* netdb.c: names of machines, in /etc/hosts or asked for with DNS (ADR-0118), and of
   services, in /etc/services (ADR-0117). */
#include <arpa/inet.h>
#include <errno.h>
#include <netdb.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

#define LINE 256
#define MOST 8                      /* addresses of a name */

/* The next word of *s, ended with a 0, or NULL at the end or at a #. */
static char *word_of(char **s) {
    char *p = *s + strspn(*s, " \t\n");
    if (*p == 0 || *p == '#')
        return NULL;
    char *end = p + strcspn(p, " \t\n#");
    *s = end;
    if (*end != 0 && *end != '#')
        *(*s)++ = 0;
    else if (*end == '#')
        *end = 0;
    return p;
}

/* The addresses of name in /etc/hosts: how many. */
static int in_hosts(const char *name, struct in_addr *out) {
    char line[LINE];
    int n = 0;
    FILE *f = fopen("/etc/hosts", "re");
    if (f == NULL)
        return 0;
    while (n < MOST && fgets(line, sizeof line, f) != NULL) {
        char *s = line;
        char *w = word_of(&s);
        if (w == NULL || inet_pton(AF_INET, w, &out[n]) != 1)
            continue;
        while ((w = word_of(&s)) != NULL) {
            if (strcasecmp(w, name) == 0) {
                n++;
                break;
            }
        }
    }
    fclose(f);
    return n;
}

/* A name in a message of DNS that begins at p: where what follows it begins, or -1
   if it does not end inside. A name is not followed to the place it points to. */
static int past_name(const unsigned char *m, int n, int p) {
    while (p < n) {
        int k = m[p];
        if (k >= 192)
            return p + 2 <= n ? p + 2 : -1;
        if (k >= 64)
            return -1;
        p += k + 1;
        if (k == 0)
            return p;
    }
    return -1;
}

/* Writes the question for the addresses of name to m: its size, or 0 if it can be no
   name of DNS. */
static int question(unsigned char *m, const char *name, unsigned int id) {
    static const unsigned char head[12] = {0, 0, 1, 0, 0, 1};  /* ask on for me; 1 question */
    int n = 12;
    memcpy(m, head, 12);
    m[0] = (unsigned char)(id >> 8 & 255);
    m[1] = (unsigned char)(id & 255);
    while (*name != 0) {
        size_t k = strcspn(name, ".");
        if (k == 0 || k > 63 || n + (int)k + 1 > 12 + 254)
            return 0;
        m[n++] = (unsigned char)k;
        memcpy(m + n, name, k);
        n += (int)k;
        name += k;
        if (*name == '.')
            name++;
    }
    m[n++] = 0;
    m[n++] = 0;
    m[n++] = 1;                     /* type A */
    m[n++] = 0;
    m[n++] = 1;                     /* class IN */
    return n == 17 ? 0 : n;         /* the root is no machine */
}

/* Whether two questions are the same, with letters of any case. */
static int same_question(const unsigned char *a, const unsigned char *b, int n) {
    for (int i = 12; i < n; i++) {
        int x = a[i], y = b[i];
        if (x != y && (x < 'A' || (x | 32) != (y | 32) || (x | 32) > 'z' || (x | 32) < 'a'))
            return 0;
    }
    return 1;
}

/* The addresses in the answer m of n octets: how many, or an error EAI_*. */
static int in_answer(const unsigned char *m, int n, int asked, struct in_addr *out) {
    int code = m[3] % 16, count = 0;
    if (code == 3)
        return EAI_NONAME;
    if (code != 0)
        return code == 2 ? EAI_AGAIN : EAI_FAIL;
    int records = m[6] * 256 + m[7];
    int p = asked;
    while (records-- > 0 && count < MOST) {
        p = past_name(m, n, p);
        if (p < 0 || p + 10 > n)
            break;
        int type = m[p] * 256 + m[p + 1], class = m[p + 2] * 256 + m[p + 3];
        int size = m[p + 8] * 256 + m[p + 9];
        p += 10;
        if (p + size > n)
            break;
        /* The machine may have another name: its record comes with the address. */
        if (type == 1 && class == 1 && size == 4)
            memcpy(&out[count++], m + p, 4);
        p += size;
    }
    return count > 0 ? count : EAI_NONAME;
}

/* Milliseconds of a clock that only counts. */
static long clock_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

/* Asks one server, twice at most: how many addresses, or an error EAI_*. */
static int ask(struct in_addr server, const char *name, struct in_addr *out) {
    unsigned char mine[300], m[513];
    struct sockaddr_in a;
    struct timespec t;
    int result = EAI_AGAIN;
    clock_gettime(CLOCK_REALTIME, &t);
    int size = question(mine, name, (unsigned int)(t.tv_nsec / 1000 + getpid() * 7919));
    if (size == 0)
        return EAI_NONAME;
    memset(&a, 0, sizeof a);
    a.sin_family = AF_INET;
    a.sin_port = htons(53);
    a.sin_addr = server;
    int s = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    if (s < 0)
        return EAI_SYSTEM;
    /* Connected, it hears only the server. */
    if (connect(s, (struct sockaddr *)&a, sizeof a) < 0) {
        close(s);
        return EAI_AGAIN;
    }
    for (int i = 0; i < 2 && result == EAI_AGAIN; i++) {
        long end = clock_ms() + 2000;
        if (send(s, mine, (size_t)size, MSG_NOSIGNAL) < 0)
            continue;
        for (;;) {
            struct pollfd w = {s, POLLIN, 0};
            long left = end - clock_ms();
            if (left <= 0 || poll(&w, 1, (int)left) <= 0)
                break;
            int n = (int)recv(s, m, sizeof m, 0);
            if (n < 0)
                break;              /* nobody has the port */
            if (n >= size && m[0] == mine[0] && m[1] == mine[1] && m[2] >= 128
                && m[4] == 0 && m[5] == 1 && same_question(m, mine, size)) {
                result = in_answer(m, n, size, out);
                break;
            }
        }
    }
    close(s);
    return result;
}

/* Asks the servers of /etc/resolv.conf, in lines "nameserver A.B.C.D", until one
   knows: how many addresses, or an error EAI_*. */
static int in_dns(const char *name, struct in_addr *out) {
    char line[LINE];
    int result = EAI_NONAME;
    FILE *f = fopen("/etc/resolv.conf", "re");
    if (f == NULL)
        return EAI_NONAME;
    while (fgets(line, sizeof line, f) != NULL) {
        char *s = line;
        struct in_addr server;
        char *w = word_of(&s);
        if (w == NULL || strcmp(w, "nameserver") != 0 || (w = word_of(&s)) == NULL
            || inet_pton(AF_INET, w, &server) != 1)
            continue;
        result = ask(server, name, out);
        if (result > 0 || result == EAI_NONAME)
            break;
    }
    fclose(f);
    return result;
}

/* The first name of an address in /etc/hosts. */
static int name_in_hosts(struct in_addr a, char *name, size_t n) {
    char line[LINE];
    int found = 0;
    FILE *f = fopen("/etc/hosts", "re");
    if (f == NULL)
        return 0;
    while (!found && fgets(line, sizeof line, f) != NULL) {
        char *s = line;
        struct in_addr b;
        char *w = word_of(&s);
        if (w == NULL || inet_pton(AF_INET, w, &b) != 1 || b.s_addr != a.s_addr)
            continue;
        w = word_of(&s);
        if (w != NULL && strlen(w) < n) {
            strcpy(name, w);
            found = 1;
        }
    }
    fclose(f);
    return found;
}

/* The service with this name, or with this port if name is NULL. Its lines are
   "http 80/tcp www". */
static struct servent *service_of(const char *name, int port, const char *protocol) {
    static char line[LINE];
    static char *none[1];
    static struct servent out;
    FILE *f = fopen("/etc/services", "re");
    if (f == NULL)
        return NULL;
    struct servent *found = NULL;
    while (found == NULL && fgets(line, sizeof line, f) != NULL) {
        char *s = line;
        char *w = word_of(&s);
        char *number = w == NULL ? NULL : word_of(&s);
        char *slash = number == NULL ? NULL : strchr(number, '/');
        if (slash == NULL)
            continue;
        *slash = 0;
        if (protocol != NULL && strcmp(slash + 1, protocol) != 0)
            continue;
        out.s_name = w;
        out.s_aliases = none;
        out.s_port = htons((unsigned short)atoi(number));
        out.s_proto = slash + 1;
        int same = name == NULL ? out.s_port == port : strcmp(w, name) == 0;
        while (!same && name != NULL && (w = word_of(&s)) != NULL)
            same = strcmp(w, name) == 0;
        if (same)
            found = &out;
    }
    fclose(f);
    return found;
}

struct servent *getservbyname(const char *name, const char *protocol) {
    return service_of(name, 0, protocol);
}

struct servent *getservbyport(int port, const char *protocol) {
    return service_of(NULL, port, protocol);
}

/* The port of a service, a number or a name, as in sockaddr_in, or −1. */
static int port_of(const char *service, int type, int flags) {
    char *end;
    if (service == NULL)
        return 0;
    long v = strtol(service, &end, 10);
    if (end != service && *end == 0)
        return v < 0 || v > 65535 ? -1 : htons((unsigned short)v);
    if (flags & AI_NUMERICSERV)
        return -1;
    struct servent *s = getservbyname(service, type == SOCK_DGRAM ? "udp" : "tcp");
    return s == NULL ? -1 : s->s_port;
}

struct answer {
    struct addrinfo info;
    struct sockaddr_in address;
};

int getaddrinfo(const char *host, const char *service, const struct addrinfo *hints,
                struct addrinfo **out) {
    static const struct addrinfo any;
    struct in_addr found[MOST];
    int n = 1;
    if (hints == NULL)
        hints = &any;
    int flags = hints->ai_flags;
    if (host == NULL && service == NULL)
        return EAI_NONAME;
    if (flags & ~(AI_PASSIVE | AI_CANONNAME | AI_NUMERICHOST | AI_NUMERICSERV))
        return EAI_BADFLAGS;
    if (hints->ai_family != AF_UNSPEC && hints->ai_family != AF_INET)
        return EAI_FAMILY;
    if (hints->ai_socktype != 0 && hints->ai_socktype != SOCK_STREAM
        && hints->ai_socktype != SOCK_DGRAM)
        return EAI_SOCKTYPE;
    if (host == NULL)
        found[0].s_addr = htonl(flags & AI_PASSIVE ? INADDR_ANY : INADDR_LOOPBACK);
    else if (!inet_aton(host, &found[0]))
        n = flags & AI_NUMERICHOST ? 0 : in_hosts(host, found);
    if (n == 0 && !(flags & AI_NUMERICHOST))
        n = in_dns(host, found);
    if (n <= 0)
        return n < 0 ? n : EAI_NONAME;
    struct addrinfo *first = NULL, **last = &first;
    int known = 0;
    for (int type = SOCK_STREAM; type <= SOCK_DGRAM; type++) {
        if (hints->ai_socktype != 0 && hints->ai_socktype != type)
            continue;
        int port = port_of(service, type, flags);
        if (port < 0)
            continue;
        known = 1;
        for (int i = 0; i < n; i++) {
            struct answer *a = calloc(1, sizeof *a);
            if (a == NULL) {
                freeaddrinfo(first);
                return EAI_MEMORY;
            }
            a->address.sin_family = AF_INET;
            a->address.sin_port = (in_port_t)port;
            a->address.sin_addr = found[i];
            a->info.ai_family = AF_INET;
            a->info.ai_socktype = type;
            a->info.ai_protocol = hints->ai_protocol != 0      ? hints->ai_protocol
                                  : type == SOCK_STREAM ? IPPROTO_TCP
                                                        : IPPROTO_UDP;
            a->info.ai_addrlen = sizeof a->address;
            a->info.ai_addr = (struct sockaddr *)&a->address;
            *last = &a->info;
            last = &a->info.ai_next;
        }
    }
    if (!known)
        return EAI_SERVICE;
    if ((flags & AI_CANONNAME) && host != NULL) {
        first->ai_canonname = strdup(host);
        if (first->ai_canonname == NULL) {
            freeaddrinfo(first);
            return EAI_MEMORY;
        }
    }
    *out = first;
    return 0;
}

void freeaddrinfo(struct addrinfo *list) {
    while (list != NULL) {
        struct addrinfo *next = list->ai_next;
        free(list->ai_canonname);
        free(list);                 /* the first member of a struct answer */
        list = next;
    }
}

const char *gai_strerror(int code) {
    switch (code) {
    case 0: return "Success";
    case EAI_BADFLAGS: return "Bad value for ai_flags";
    case EAI_NONAME: return "Name or service not known";
    case EAI_AGAIN: return "Temporary failure in name resolution";
    case EAI_FAIL: return "Non-recoverable failure in name resolution";
    case EAI_FAMILY: return "ai_family not supported";
    case EAI_SOCKTYPE: return "ai_socktype not supported";
    case EAI_SERVICE: return "Servname not supported for ai_socktype";
    case EAI_MEMORY: return "Memory allocation failure";
    case EAI_SYSTEM: return "System error";
    case EAI_OVERFLOW: return "Argument buffer overflow";
    default: return "Unknown error";
    }
}

int getnameinfo(const struct sockaddr *address, socklen_t length, char *host, socklen_t hosts,
                char *service, socklen_t services, int flags) {
    const struct sockaddr_in *a = (const struct sockaddr_in *)address;
    if (length < sizeof *a || a->sin_family != AF_INET)
        return EAI_FAMILY;
    if (host != NULL && hosts > 0
        && ((flags & NI_NUMERICHOST) || !name_in_hosts(a->sin_addr, host, hosts))) {
        if ((flags & NI_NAMEREQD) && !(flags & NI_NUMERICHOST))
            return EAI_NONAME;
        if (inet_ntop(AF_INET, &a->sin_addr, host, hosts) == NULL)
            return EAI_OVERFLOW;
    }
    if (service != NULL && services > 0) {
        struct servent *s = flags & NI_NUMERICSERV
                                ? NULL
                                : getservbyport(a->sin_port, flags & NI_DGRAM ? "udp" : "tcp");
        int n = s != NULL ? snprintf(service, services, "%s", s->s_name)
                          : snprintf(service, services, "%d", ntohs(a->sin_port));
        if (n >= (int)services)
            return EAI_OVERFLOW;
    }
    return 0;
}

/* The tables of names, one entry after another. Machines are the lines of /etc/hosts,
   services those of /etc/services, protocols the three that there are, and no network
   has a name. */
static FILE *table[2];

static char *next_line(int which, const char *path, char *line) {
    if (table[which] == NULL)
        table[which] = fopen(path, "re");
    return table[which] == NULL ? NULL : fgets(line, LINE, table[which]);
}

static void set_table(int which) {
    if (table[which] != NULL)
        fclose(table[which]);
    table[which] = NULL;
}

struct servent *getservent(void) {
    static char line[LINE];
    static char *none[1];
    static struct servent out;
    while (next_line(0, "/etc/services", line) != NULL) {
        char *s = line;
        char *w = word_of(&s);
        char *number = w == NULL ? NULL : word_of(&s);
        char *slash = number == NULL ? NULL : strchr(number, '/');
        if (slash == NULL)
            continue;
        *slash = 0;
        out.s_name = w;
        out.s_aliases = none;
        out.s_port = htons((unsigned short)atoi(number));
        out.s_proto = slash + 1;
        return &out;
    }
    return NULL;
}

void setservent(int stay) {
    (void)stay;
    set_table(0);
}

void endservent(void) {
    set_table(0);
}

struct hostent *gethostent(void) {
    static char line[LINE];
    static struct in_addr address;
    static char *addresses[2] = {(char *)&address, NULL};
    static char *aliases[8];
    static struct hostent out;
    while (next_line(1, "/etc/hosts", line) != NULL) {
        char *s = line;
        char *w = word_of(&s);
        if (w == NULL || inet_pton(AF_INET, w, &address) != 1 || (w = word_of(&s)) == NULL)
            continue;
        int n = 0;
        out.h_name = w;
        while (n < 7 && (w = word_of(&s)) != NULL)
            aliases[n++] = w;
        aliases[n] = NULL;
        out.h_aliases = aliases;
        out.h_addrtype = AF_INET;
        out.h_length = sizeof address;
        out.h_addr_list = addresses;
        return &out;
    }
    return NULL;
}

void sethostent(int stay) {
    (void)stay;
    set_table(1);
}

void endhostent(void) {
    set_table(1);
}

static char *no_alias[1];
static struct protoent protocols[3] = {
    {"icmp", no_alias, IPPROTO_ICMP}, {"tcp", no_alias, IPPROTO_TCP}, {"udp", no_alias, IPPROTO_UDP}
};
static int next_protocol;

struct protoent *getprotoent(void) {
    return next_protocol < 3 ? &protocols[next_protocol++] : NULL;
}

struct protoent *getprotobyname(const char *name) {
    for (int i = 0; i < 3; i++) {
        if (strcmp(protocols[i].p_name, name) == 0)
            return &protocols[i];
    }
    return NULL;
}

struct protoent *getprotobynumber(int number) {
    for (int i = 0; i < 3; i++) {
        if (protocols[i].p_proto == number)
            return &protocols[i];
    }
    return NULL;
}

void setprotoent(int stay) {
    (void)stay;
    next_protocol = 0;
}

void endprotoent(void) {
    next_protocol = 0;
}

struct netent *getnetent(void) {
    return NULL;
}

struct netent *getnetbyname(const char *name) {
    (void)name;
    return NULL;
}

struct netent *getnetbyaddr(uint32_t net, int type) {
    (void)net;
    (void)type;
    return NULL;
}

void setnetent(int stay) {
    (void)stay;
}

void endnetent(void) {
}
