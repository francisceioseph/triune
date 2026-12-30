/* Test setting SO_RCVBUF on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value = 2;
	socklen_t valuelen = sizeof(value);
	// SO_RCVBUF is required.
	if ( setsockopt(fd, SOL_SOCKET, SO_RCVBUF, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_RCVBUF");
	return 0;
}
