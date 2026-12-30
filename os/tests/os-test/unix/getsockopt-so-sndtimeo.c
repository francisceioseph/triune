/* Test getting SO_SNDTIMEO on a fresh socket. */

#include "suite.h"

#include <sys/select.h> /* struct timeval */

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	struct timeval value;
	socklen_t valuelen = sizeof(value);
	// SO_SNDTIMEO is required to work and isn't restricted to certain types of
	// sockets or modes. The default is 0.000000.
	if ( getsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_SNDTIMEO");
	printf("%ji.%06ld\n", (intmax_t) value.tv_sec, (long) value.tv_usec);
	return 0;
}
