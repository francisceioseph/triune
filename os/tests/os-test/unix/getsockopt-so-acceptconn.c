/* Test getting SO_ACCEPTCONN on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value;
	socklen_t valuelen = sizeof(value);
	// SO_ACCEPTCONN is required to work and isn't restricted to certain types
	// of sockets and states. The default state is 0.
	if ( getsockopt(fd, SOL_SOCKET, SO_ACCEPTCONN, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_ACCEPTCONN");
	if ( value != 0 )
		value = 1;
	printf("%d\n", value);
	return 0;
}
