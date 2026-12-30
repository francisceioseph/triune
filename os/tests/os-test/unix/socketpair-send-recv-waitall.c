/* Test Unix socket send and recv with MSG_WAITALL. */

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
	amount = recv(server, buf, sizeof(buf), MSG_WAITALL);
	if ( amount < 0 )
		err(1, "server recv");
	if ( amount != 2 )
		errx(1, "server recv did not return 2");
	if ( buf[0] != 'x' || buf[1] != 'y' )
		errx(1, "server did not receive xy");
	// The test is supposed to exit 0.
	return 0;
}
