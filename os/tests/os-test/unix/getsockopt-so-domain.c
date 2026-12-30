/* Test getting SO_DOMAIN on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value;
	socklen_t valuelen = sizeof(value);
	// SO_DOMAIN is required to work and isn't restricted to certain types of
	// sockets or modes. The value is AF_UNIX.
	if ( getsockopt(fd, SOL_SOCKET, SO_DOMAIN, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_DOMAIN");
	if ( value == AF_UNIX )
		printf("AF_UNIX\n");
	else
		printf("%d\n", value);
	return 0;
}
