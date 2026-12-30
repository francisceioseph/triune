/* Test Unix socket connected sendmsg with a destination set. */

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
	int listener = socket(AF_UNIX, SOCK_STREAM, 0);
	if ( listener < 0 )
		err(1, "socket");
	struct sockaddr_un local = { .sun_family = AF_UNIX };
	if ( sizeof(local.sun_path) <= strlen(socket_path) )
		errx(1, "path is too long for a unix socket: %s", socket_path);
	strcpy(local.sun_path, socket_path);
	if ( bind(listener, (struct sockaddr*) &local, sizeof(local)) < 0 )
		err(1, "bind");
	if ( listen(listener, 1) < 0 )
		err(1, "listen");
	int fds[2];
	if ( socketpair(AF_UNIX, SOCK_STREAM, 0, fds) < 0 )
		err(1, "socketpair");
	int client = fds[0];
	int server = fds[1];
	ssize_t amount;
	char c = 'x';
	struct iovec iov = { .iov_base = &c, .iov_len = 1 };
	struct msghdr hdr =
	{
		.msg_iov = &iov,
		.msg_iovlen = 1,
		.msg_name = (struct sockaddr*) &local,
		.msg_namelen = sizeof(local),
	};
	// sendmsg is supposed to fail EISCONN because the socket is already
	// connected.
	amount = sendmsg(client, &hdr, 0);
	if ( amount < 0 )
		err(1, "sendmsg");
	if ( amount != 1 )
		errx(1, "sendmsg did not return 1");
	// The call wasn't supposed to succeed. Figure out where the byte actually
	// got sent to. exit 0 means the server actually got it.
	if ( fcntl(server, F_SETFL, O_NONBLOCK) < 0 )
		err(1, "fcntl F_SETFL O_NONBLOCK");
	char x;
	amount = recv(server, &x, sizeof(x), 0);
	if ( amount < 0 )
		err(1, "recv");
	if ( amount != 1 )
		errx(1, "recv did not return 1");
	if ( x != 'x' )
		errx(1, "did not receive x");
	return 0;
}
