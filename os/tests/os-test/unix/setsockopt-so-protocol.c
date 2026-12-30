/*[nonstandard]*/
/* Test setting SO_PROTOCOL on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int protocol;
	socklen_t protocollen = sizeof(protocol);
	if ( getsockopt(fd, SOL_SOCKET, SO_PROTOCOL, &protocol, &protocollen) < 0 )
		protocol = 0;
	int value = protocol;
	socklen_t valuelen = sizeof(value);
	// POSIX forgot to say that setting SO_PROTOCOL is unspecified, but this
	// seems like an editorial oversight, and it has the exact same reasons and
	// as SO_TYPE which is unspecified. In practice, it does not work and fail
	// ENOPROTOOPT.
	if ( setsockopt(fd, SOL_SOCKET, SO_PROTOCOL, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_PROTOCOL");
	return 0;
}
