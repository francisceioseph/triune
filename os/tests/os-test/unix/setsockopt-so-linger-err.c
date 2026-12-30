/* Test setting SO_LINGER on a fresh socket. */

#include "suite.h"

int main(void)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	struct linger value = { .l_onoff = -1, .l_linger = -1 };
	socklen_t valuelen = sizeof(value);
	// SO_LINGER is required, but its details are protocol specific. POSIX does
	// not say how invalid values are treated. In practice we observe
	// silently accepting the values, failing with EINVAL (not an error
	// specified for POSIX, and failing with EDOM (at least for the .l_linger
	// field). EDOM is probably the best error in my opinion.
	if ( setsockopt(fd, SOL_SOCKET, SO_LINGER, &value, valuelen) < 0 )
		err(1, "setsockopt: SO_LINGER");
	return 0;
}
