/* Test setting SO_BROADCAST on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value = 1;
	socklen_t valuelen = sizeof(value);
	// Support for SO_BROADCAST is protocol specific and may fail ENOPROTOOPT.
	if ( setsockopt(fd, SOL_SOCKET, SO_BROADCAST, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_BROADCAST");
	return 0;
}
