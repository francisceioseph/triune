/* Test setting SO_RCVTIMEO on a fresh socket. */

#include "suite.h"

#include <sys/select.h> /* struct timeval */

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	struct timeval value = { .tv_sec = 1, .tv_usec = 0 };
	socklen_t valuelen = sizeof(value);
	// It is implementation defined whether the SO_RCVTIMEO option can be set
	// and it may fail ENOPROTOOPT.
	if ( setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_RCVTIMEO");
	return 0;
}
