/* Test getting SO_BROADCAST on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value;
	socklen_t valuelen = sizeof(value);
	// Support for SO_BROADCAST is protocol specific and may fail ENOPROTOOPT.
	// The default state is 0 if implemented.
	if ( getsockopt(fd, SOL_SOCKET, SO_BROADCAST, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_BROADCAST");
	printf("%d\n", value);
	return 0;
}
