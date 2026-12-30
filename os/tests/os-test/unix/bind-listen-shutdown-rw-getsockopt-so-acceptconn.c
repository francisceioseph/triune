/* Test getting SO_ACCEPTCONN on a listening socket shut down for read+write. */

#include "suite.h"

static char* tmpdir;
static char* socket_path;

static void cleanup(void)
{
	if ( socket_path )
		unlink(socket_path);
	if ( tmpdir )
		rmdir(tmpdir);
}

int main(void)
{
	if ( atexit(cleanup) )
		err(1, "atexit");
	tmpdir = create_tmpdir();
	if ( !(socket_path = join_paths(tmpdir, "socket")) )
		err(1, "malloc");
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( fd < 0 )
		err(1, "socket");
	struct sockaddr_un local = { .sun_family = AF_UNIX };
	if ( sizeof(local.sun_path) <= strlen(socket_path) )
		errx(1, "path is too long for a unix socket: %s", socket_path);
	strcpy(local.sun_path, socket_path);
	if ( bind(fd, (struct sockaddr*) &local, sizeof(local)) < 0 )
		err(1, "bind");
	if ( listen(fd, 1) < 0 )
		err(1, "listen");
	// POSIX says shutdown shall fail ENOTCONN because the socket was not
	// connected. However, some systems have a nonstandard extension where
	// shutdown succeeds and inhibits further incoming connections on the
	// listening socket. We allow this behavior as a nonstandard extension.
	if ( shutdown(fd, SHUT_RDWR) < 0 )
		err(1, "shutdown");
	int value;
	socklen_t valuelen = sizeof(value);
	// SO_ACCEPTCONN is required to work, and the de facto nonstandard behavior
	// is that it continues to return nonzero in this state.
	// It may also fail EINVAL after shutdown (but no systems do this).
	if ( getsockopt(fd, SOL_SOCKET, SO_ACCEPTCONN, &value, &valuelen) < 0 )
		err(1, "getsockopt: SO_ACCEPTCONN");
	if ( value != 0 )
		value = 1;
	printf("%d\n", value);
	return 0;
}
