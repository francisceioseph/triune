/* Test Unix socket send and recv with MSG_WAITALL awoken by a closed socket. */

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
	char buf[2];
	pid_t pid = fork();
	if ( pid < 0 )
		err(1, "fork");
	if ( !pid )
	{
		struct timespec delay = { .tv_nsec = 100 * 1000 * 1000 };
		nanosleep(&delay, NULL);
		close(client);
		exit(0);
	}
	close(client);
	alarm(1);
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
