/* Test setting SO_OOBINLINE on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value = 1;
	socklen_t valuelen = sizeof(value);
	// SO_OOBINLINE is required to work on protocols with out of band data. It
	// is unspecified whether Unix sockets support out of band data.
	if ( setsockopt(fd, SOL_SOCKET, SO_OOBINLINE, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_OOBINLINE");
	return 0;
}
