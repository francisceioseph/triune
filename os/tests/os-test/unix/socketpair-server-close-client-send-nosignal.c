/* Test Unix socket server close and client send with MSG_NOSIGNAL. */

#include "suite.h"

int main(void)
{
	signal(SIGPIPE, sigpipe);
	int fds[2];
	if ( socketpair(AF_UNIX, SOCK_STREAM, 0, fds) < 0 )
		err(1, "socketpair");
	int client = fds[0];
	int server = fds[1];
	close(server);
	ssize_t amount;
	char c = 'x';
	amount = send(client, &c, sizeof(c), MSG_NOSIGNAL);
	// The test is supposed to fail EPIPE.
	if ( amount < 0 && errno == EPIPE )
		warn("client send");
	else if ( amount < 0 )
		err(1, "client send");
	else
		errx(1, "client send did not fail");
	return 0;
}
