/* Test setting SO_DONTROUTE on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value = 1;
	socklen_t valuelen = sizeof(value);
	// Support for SO_DONTROUTE is protocol specific and may fail ENOPROTOOPT.
	// OpenBSD may fail EOPNOTSUPP, which is allowed as a nonstandard extension
	// in the name of rejecting invalid values.
	if ( setsockopt(fd, SOL_SOCKET, SO_DONTROUTE, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_DONTROUTE");
	return 0;
}
