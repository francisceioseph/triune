/* if.c: the names and numbers of the interfaces (<net/if.h>), which are always the two of
   the kernel (ADR-0117). */
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <ifaddrs.h>
#include <net/if.h>
#include <netinet/in.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static const char *const names[2] = {"lo", "eth0"};

unsigned int if_nametoindex(const char *name) {
    for (unsigned int i = 0; i < 2; i++) {
        if (strcmp(names[i], name) == 0)
            return i + 1;
    }
    errno = ENODEV;
    return 0;
}

char *if_indextoname(unsigned int index, char *name) {
    if (index < 1 || index > 2) {
        errno = ENXIO;
        return NULL;
    }
    return strcpy(name, names[index - 1]);
}

struct if_nameindex *if_nameindex(void) {
    struct if_nameindex *list = calloc(3, sizeof *list);
    for (unsigned int i = 0; list != NULL && i < 2; i++) {
        list[i].if_index = i + 1;
        list[i].if_name = (char *)names[i];
    }
    return list;
}

void if_freenameindex(struct if_nameindex *list) {
    free(list);
}

/* An interface with its address, in one block. */
struct one {
    struct ifaddrs first;         /* must be the first */
    struct sockaddr_in address, mask;
};

static struct ifaddrs *entry(int which, uint32_t address, int bits, struct ifaddrs *next) {
    struct one *o = calloc(1, sizeof *o);
    if (o == NULL)
        return NULL;
    o->address.sin_family = o->mask.sin_family = AF_INET;
    o->address.sin_addr.s_addr = address;
    o->mask.sin_addr.s_addr = htonl(bits == 0 ? 0 : 0xffffffffU << (32 - bits));
    o->first.ifa_next = next;
    o->first.ifa_name = (char *)names[which];
    o->first.ifa_flags = IFF_UP | IFF_RUNNING | (which == 0 ? IFF_LOOPBACK : 0);
    o->first.ifa_addr = (struct sockaddr *)&o->address;
    o->first.ifa_netmask = (struct sockaddr *)&o->mask;
    return &o->first;
}

/* lo, and eth0 if there is a cable: the first line of /dev/network says so. */
int getifaddrs(struct ifaddrs **list) {
    char line[300], host[16];
    int station, bits;
    struct in_addr a;
    struct ifaddrs *eth = NULL;
    int fd = open("/dev/network", O_RDONLY | O_CLOEXEC);
    ssize_t n = fd < 0 ? 0 : read(fd, line, sizeof line - 1);
    if (fd >= 0)
        close(fd);
    line[n < 0 ? 0 : n] = 0;
    if (sscanf(line, "station %d address %15[0-9.]/%d", &station, host, &bits) == 3
        && inet_pton(AF_INET, host, &a) == 1 && (eth = entry(1, a.s_addr, bits, NULL)) == NULL)
        return -1;
    *list = entry(0, htonl(INADDR_LOOPBACK), 8, eth);
    if (*list == NULL) {
        free(eth);
        return -1;
    }
    return 0;
}

void freeifaddrs(struct ifaddrs *list) {
    while (list != NULL) {
        struct ifaddrs *next = list->ifa_next;
        free(list);
        list = next;
    }
}
