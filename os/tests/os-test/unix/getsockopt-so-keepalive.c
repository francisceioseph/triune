/* Test getting SO_KEEPALIVE on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value;
	socklen_t valuelen = sizeof(value);
	// SO_KEEPALIVE is required to work on connection type sockets, even though
	// its behavior is implementation defined. The default state is 0.
	if ( getsockopt(fd, SOL_SOCKET, SO_KEEPALIVE, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_KEEPALIVE");
	printf("%d\n", value);
	return 0;
}
