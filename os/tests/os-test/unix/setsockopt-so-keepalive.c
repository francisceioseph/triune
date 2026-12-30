/* Test setting SO_KEEPALIVE on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value = 1;
	socklen_t valuelen = sizeof(value);
	// SO_KEEPALIVE is required, but its behavior is protocol specific and may
	// simply do nothing.
	if ( setsockopt(fd, SOL_SOCKET, SO_KEEPALIVE, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_KEEPALIVE");
	return 0;
}
