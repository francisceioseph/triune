/* Test getting SO_DONTROUTE on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value;
	socklen_t valuelen = sizeof(value);
	// Support for SO_DONTROUTE is protocol specific and may fail ENOPROTOOPT.
	// The default state is 0.
	if ( getsockopt(fd, SOL_SOCKET, SO_DONTROUTE, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_DONTROUTE");
	printf("%d\n", value);
	return 0;
}
