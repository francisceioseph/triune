/* netdb.c: names of machines, in /etc/hosts, and of services, in /etc/services
   (ADR-0117). */
#include <arpa/inet.h>
#include <errno.h>
#include <netdb.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>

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
    FILE *f = fopen("/etc/hosts", "r");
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

/* The first name of an address in /etc/hosts. */
static int name_in_hosts(struct in_addr a, char *name, size_t n) {
    char line[LINE];
    int found = 0;
    FILE *f = fopen("/etc/hosts", "r");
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
    FILE *f = fopen("/etc/services", "r");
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
    if (n == 0)
        return EAI_NONAME;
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
