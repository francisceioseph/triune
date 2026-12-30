/* Test Unix socket send and recv with nonblocking MSG_WAITALL. */

#include "suite.h"

int main(void)
{
	int fds[2];
	if ( socketpair(AF_UNIX, SOCK_STREAM, 0, fds) < 0 )
		err(1, "socketpair");
	int client = fds[0];
	int server = fds[1];
	ssize_t amount;
	char c = 'x';
	amount = send(client, &c, sizeof(c), 0);
	if ( amount < 0 )
		err(1, "client send");
	if ( amount != 1 )
		errx(1, "client send did not return 1");
	if ( fcntl(server, F_SETFL, O_NONBLOCK) < 0 )
		err(1, "fcntl F_SETFL O_NONBLOCK");
	char buf[2];
	alarm(1); // OpenBSD times out.
	// "MSG_WAITALL On SOCK_STREAM sockets this requests that the function block
	//  until the full amount of data can be returned. The function may return
	//  the smaller amount of data if the socket is a message-based socket, if a
	//  signal is caught, if the connection is terminated, if MSG_PEEK was
	//  specified, or if an error is pending for the socket."
	// There is no specific allowance for a short read if O_NONBLOCK is set,
	// without any of the other listed conditions. For that reason, this test
	// is supposed to fail EWOULDBLOCK/EAGAIN. This only happens on some systems
	// like AIX, DragonFly, and NetBSD. There is a valid case to amend the
	// standard with an allowance for a short read on O_NONBLOCK since many
	// systems do this. The combination of O_NONBLOCK + MSG_WAITALL isn't really
	// useful though because you can't poll for the required amount of data,
	// unless you set SO_RCVLOWAT, which is not a required feature.
	amount = recv(server, buf, sizeof(buf), MSG_WAITALL);
	alarm(0);
	if ( amount < 0 )
		err(1, "server recv");
	if ( amount != 1 )
		errx(1, "server recv did not return 1");
	if ( buf[0] != 'x' )
		errx(1, "server did not receive x");
	return 0;
}
