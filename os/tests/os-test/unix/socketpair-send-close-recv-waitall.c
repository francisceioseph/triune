/* Test Unix socket send and recv with MSG_WAITALL after a close. */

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
	close(client);
	char buf[2];
	amount = recv(server, buf, sizeof(buf), MSG_WAITALL);
	if ( amount < 0 )
		err(1, "server recv");
	if ( amount != 1 )
		errx(1, "server recv did not return 1");
	if ( buf[0] != 'x' )
		errx(1, "server did not receive x");
	// The test is supposed to exit 0.
	return 0;
}
