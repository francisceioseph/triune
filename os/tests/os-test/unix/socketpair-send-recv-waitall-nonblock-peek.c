/* Test Unix socket send and recv with nonblocking MSG_WAITALL MSG_PEEK. */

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
	alarm(1);
	// "MSG_WAITALL On SOCK_STREAM sockets this requests that the function block
	//  until the full amount of data can be returned. The function may return
	//  the smaller amount of data if the socket is a message-based socket, if a
	//  signal is caught, if the connection is terminated, if MSG_PEEK was
	//  specified, or if an error is pending for the socket."
	// MSG_PEEK is on the list of allowed conditions for a short read
	amount = recv(server, buf, sizeof(buf), MSG_WAITALL | MSG_PEEK);
	alarm(0);
	// The test may fail EWOULDBLOCK/EAGAIN if short read semantics are not
	// implemented.
	if ( amount < 0 )
		err(1, "server recv");
	if ( amount != 1 )
		errx(1, "server recv did not return 1");
	if ( buf[0] != 'x' )
		errx(1, "server did not receive x");
	// Or it may exit 0 because a short read of 1 byte happened.
	return 0;
}
