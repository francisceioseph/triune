/* Test setting SO_SNDBUF on a connected socket. */

#include "suite.h"

int main(void)
{
	int fds[2];
	if ( socketpair(AF_UNIX, SOCK_STREAM, 0, fds) < 0 )
		err(1, "socketpair");
	int client = fds[0];
	int value = 2;
	socklen_t valuelen = sizeof(value);
	// SO_SNDBUF is required.
	if ( setsockopt(client, SOL_SOCKET, SO_SNDBUF, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_SNDBUF");
	return 0;
}
