/* Test getting SO_SNDBUF on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value;
	socklen_t valuelen = sizeof(value);
	// SO_SNDBUF is required to work even though its operation is
	// implementation specific. The default state is at least one byte.
	if ( getsockopt(fd, SOL_SOCKET, SO_SNDBUF, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_SNDBUF");
	if ( 1 <= value )
		printf("1 <=\n");
	else
		printf("%d\n", value);
	return 0;
}
