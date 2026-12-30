/* Test getting SO_ERROR on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value;
	socklen_t valuelen = sizeof(value);
	// SO_ERROR is required to work and isn't restricted to certain types of
	// sockets or modes. The default state is 0.
	if ( getsockopt(fd, SOL_SOCKET, SO_ERROR, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_ERROR");
	if ( value )
	{
		errno = value;
		err(1, "SO_ERROR");
	}
	printf("%d\n", value);
	return 0;
}
