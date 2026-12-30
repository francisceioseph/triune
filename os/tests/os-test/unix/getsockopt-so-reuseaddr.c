/* Test getting SO_REUSEADDR on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	int value;
	socklen_t valuelen = sizeof(value);
	// SO_REUSEADDR is required to work even though its operation is
	// implementation specific. The default state is 0.
	if ( getsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_REUSEADDR");
	printf("%d\n", value);
	return 0;
}
