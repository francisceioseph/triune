/* Test setting SO_DEBUG on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value = 1;
	socklen_t valuelen = sizeof(value);
	// SO_DEBUG is required, but the semantics are implementation defined and
	// may e.g. fail EACCES without root, although it just succeeds on all other
	// systems than Linux.
	if ( setsockopt(fd, SOL_SOCKET, SO_DEBUG, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_DEBUG");
	return 0;
}
