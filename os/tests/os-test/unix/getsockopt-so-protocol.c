/* Test getting SO_PROTOCOL on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value;
	socklen_t valuelen = sizeof(value);
	// SO_PROTOCOL is required to work and isn't restricted to certain types of
	// sockets or modes. The value is 0 (if no protocol is chosen by socket(2))
	// or PF_UNIX (nonstandard extension for the protocol used on Unix sockets).
	if ( getsockopt(fd, SOL_SOCKET, SO_PROTOCOL, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_PROTOCOL");
#ifdef PF_UNIX
	if ( value == PF_UNIX )
		printf("PF_UNIX\n");
	else
#endif
		printf("%d\n", value);
	return 0;
}
