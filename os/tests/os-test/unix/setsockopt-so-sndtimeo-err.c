/* Test setting SO_SNDTIMEO on a fresh socket. */

#include "suite.h"

#include <sys/select.h> /* struct timeval */

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	struct timeval value = { .tv_sec = -1, .tv_usec = 0 };
	socklen_t valuelen = sizeof(value);
	// It is implementation defined whether the SO_SNDTIMEO option can be set
	// and it may fail ENOPROTOOPT. POSIX says that invalid values are rejected
	// with EDOM if the option can be set. Well, technically it mentions values
	// that are too big, but presumably it would extend to too small values too.
	if ( setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_SNDTIMEO");
	return 0;
}
