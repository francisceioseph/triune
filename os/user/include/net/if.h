/* <net/if.h>: the interfaces of the network (ADR-0117): lo, of the machine alone, and
   eth0. */
#ifndef _NET_IF_H
#define _NET_IF_H
#define IF_NAMESIZE 16
#define IFF_UP 1
#define IFF_LOOPBACK 8
#define IFF_RUNNING 64
struct if_nameindex {
    unsigned int if_index;
    char *if_name;
};
unsigned int if_nametoindex(const char *name);
char *if_indextoname(unsigned int index, char *name);
struct if_nameindex *if_nameindex(void);
void if_freenameindex(struct if_nameindex *list);
#endif
