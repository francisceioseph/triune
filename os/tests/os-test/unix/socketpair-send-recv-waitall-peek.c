/* Test Unix socket send and recv with MSG_WAITALL MSG_PEEK. */

#include "suite.h"

int main(void)
{
	int fds[2];
	if ( socketpair(AF_UNIX, SOCK_STREAM, 0, fds) < 0 )
		err(1, "socketpair");
	int client = fds[0];
	int server = fds[1];
	ssize_t amount;
	pid_t pid = fork();
	if ( pid < 0 )
		err(1, "fork");
	if ( !pid )
	{
		struct timespec delay = { .tv_nsec = 100 * 1000 * 1000 };
		nanosleep(&delay, NULL);
		char c = 'x';
		amount = send(client, &c, sizeof(c), 0);
		if ( amount < 0 )
			err(1, "first client send");
		if ( amount != 1 )
			errx(1, "first client send did not return 1");
		nanosleep(&delay, NULL);
		char d = 'y';
		amount = send(client, &d, sizeof(d), 0);
		if ( amount < 0 )
			err(1, "second client send");
		if ( amount != 1 )
			errx(1, "second client send did not return 1");
		exit(0);
	}
	char buf[2];
	// "MSG_WAITALL On SOCK_STREAM sockets this requests that the function block
	//  until the full amount of data can be returned. The function may return
	//  the smaller amount of data if the socket is a message-based socket, if a
	//  signal is caught, if the connection is terminated, if MSG_PEEK was
	//  specified, or if an error is pending for the socket."
	// MSG_PEEK is allowed to do a short write when combined with MSG_WAITALL,
	// but MSG_PEEK is still required to at least read one byte when blocking.
	amount = recv(server, buf, sizeof(buf), MSG_WAITALL | MSG_PEEK);
	if ( amount < 0 )
		err(1, "server recv");
	if ( amount != 1 && amount != 2 )
		errx(1, "server recv did not return 1 or 2");
	if ( buf[0] != 'x' )
		errx(1, "server did not receive x");
	if ( amount == 2 && buf[1] != 'y' )
		errx(1, "server did not receive xy");
	printf("%zi\n", amount);
	return 0;
}
