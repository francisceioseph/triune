/* Test getting SO_RCVBUF on a connected socket. */

#include "suite.h"

int main(void)
{
	int fds[2];
	if ( socketpair(AF_UNIX, SOCK_STREAM, 0, fds) < 0 )
		err(1, "socketpair");
	int client = fds[0];
	int value;
	socklen_t valuelen = sizeof(value);
	// SO_RCVBUF is required to work and isn't restricted to certain types of
	// sockets or modes. The default state is at least one byte.
	if ( getsockopt(client, SOL_SOCKET, SO_RCVBUF, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_RCVBUF");
	if ( 1 <= value )
		printf("1 <=\n");
	else
		printf("%d\n", value);
	return 0;
}
