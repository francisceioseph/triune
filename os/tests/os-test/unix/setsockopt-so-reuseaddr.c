/* Test setting SO_REUSEADDR on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value = 1;
	// SO_REUSEADDR is required, but its operation is implementation defined.
	socklen_t valuelen = sizeof(value);
	if ( setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_REUSEADDR");
	return 0;
}
