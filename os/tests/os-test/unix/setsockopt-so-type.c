/*[nonstandard]*/
/* Test setting SO_TYPE on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value = SOCK_STREAM;
	socklen_t valuelen = sizeof(value);
	// The behavior of setting SO_TYPE is unspecified. In practice, it
	// does not work and fail ENOPROTOOPT.
	if ( setsockopt(fd, SOL_SOCKET, SO_TYPE, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_TYPE");
	return 0;
}
