/* Test getting SO_SNDLOWAT on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value;
	socklen_t valuelen = sizeof(value);
	if ( getsockopt(fd, SOL_SOCKET, SO_SNDLOWAT, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_SNDLOWAT");
	// SO_SNDLOWAT is required to work even though its operation is
	// implementation specific. The default state is implementation and
	// protocol specific.
	if ( 2 <= value )
		printf("2 <=\n");
	else
		printf("%d\n", value);
	return 0;
}
