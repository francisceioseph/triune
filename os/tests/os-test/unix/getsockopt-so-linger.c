/* Test getting SO_LINGER on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	struct linger value;
	socklen_t valuelen = sizeof(value);
	// SO_LINGER is required to work on connection type sockets, even though
	// its behavior is implementation defined. The default state is 0 and 0.
	if ( getsockopt(fd, SOL_SOCKET, SO_LINGER, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_LINGER");
	printf("l_onoff = %d, l_linger = %d\n", value.l_onoff, value.l_linger);
	return 0;
}
