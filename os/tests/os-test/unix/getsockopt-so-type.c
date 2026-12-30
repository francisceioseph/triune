/* Test getting SO_TYPE on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value;
	socklen_t valuelen = sizeof(value);
	// SO_TYPE is required to work and isn't restricted to certain types of
	// sockets or modes. The value is SOCK_STREAM.
	if ( getsockopt(fd, SOL_SOCKET, SO_TYPE, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_TYPE");
	if ( value == SOCK_STREAM )
		printf("SOCK_STREAM\n");
	else
		printf("%d\n", value);
	return 0;
}
