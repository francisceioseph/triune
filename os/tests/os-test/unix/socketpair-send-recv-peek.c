/* Test Unix socket send and recv with MSG_PEEK. */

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
	char x1, x2, x3;
	amount = recv(server, &x1, sizeof(x1), MSG_PEEK);
	if ( amount < 0 )
		err(1, "first server recv");
	if ( amount != 1 )
		errx(1, "first server recv did not return 1");
	if ( x1 != 'x' )
		errx(1, "first server did not receive x");
	amount = recv(server, &x2, sizeof(x2), 0);
	if ( amount < 0 )
		err(1, "second server recv");
	if ( amount != 1 )
		errx(1, "second server recv did not return 1");
	if ( x2 != 'x' )
		errx(1, "second server did not receive x");
	if ( fcntl(server, F_SETFL, O_NONBLOCK) < 0 )
		err(1, "fcntl F_SETFL O_NONBLOCK");
	amount = recv(server, &x3, sizeof(x3), 0);
	if ( amount < 0 )
	{
		if ( errno != EWOULDBLOCK && errno != EAGAIN )
			err(1, "third server recv");
	}
	else
		errx(1, "third server recv did not EWOULDBLOCK/EAGAIN");
	// The test is supposed to exit 0.
	return 0;
}
