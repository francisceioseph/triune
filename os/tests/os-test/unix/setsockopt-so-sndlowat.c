/* Test setting SO_SNDLOWAT on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value = 2;
	socklen_t valuelen = sizeof(value);
	// It is implementation defined whether the SO_SNDLOWAT option can be set
	// and it may fail ENOPROTOOPT.
	if ( setsockopt(fd, SOL_SOCKET, SO_SNDLOWAT, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_SNDLOWAT");
	return 0;
}
