/* <arpa/inet.h>: addresses as text (ADR-0117). */
#ifndef _ARPA_INET_H
#define _ARPA_INET_H
#include <netinet/in.h>
in_addr_t inet_addr(const char *s);
int inet_aton(const char *s, struct in_addr *a);
char *inet_ntoa(struct in_addr a);
int inet_pton(int family, const char *s, void *a);
const char *inet_ntop(int family, const void *a, char *s, socklen_t n);
#endif
