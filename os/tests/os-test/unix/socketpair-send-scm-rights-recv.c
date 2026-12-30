/* Test passing a file descriptor over a Unix socket. */

#include "suite.h"

union control
{
	struct cmsghdr cmsghdr;
	char cmsgdata[CMSG_SPACE(sizeof(int))];
};

int main(void)
{
	int fds[2];
	if ( socketpair(AF_UNIX, SOCK_STREAM, 0, fds) < 0 )
		err(1, "socketpair");
	int client = fds[0];
	int server = fds[1];
	FILE* fp = tmpfile();
	if ( !fp )
		err(1, "tmpfile");
	int fd = fileno(fp);
	struct stat fp_st;
	if ( fstat(fd, &fp_st) < 0 )
		err(1, "fstat fd");
	struct iovec iov = { 0 };
	union control control = { 0 };
	struct msghdr msg =
	{
		.msg_iov = &iov,
		.msg_iovlen = 1,
		.msg_control = &control,
		.msg_controllen = sizeof(control),
	};
	ssize_t amount;
	pid_t pid = fork();
	if ( pid < 0 )
		err(1, "fork");
	if ( !pid )
	{
		close(server);
		char c = 'x';
		iov.iov_base = &c;
		iov.iov_len = sizeof(c);
		struct cmsghdr* cmsg = CMSG_FIRSTHDR(&msg);
		cmsg->cmsg_len = CMSG_LEN(sizeof(int));
		cmsg->cmsg_level = SOL_SOCKET;
		cmsg->cmsg_type = SCM_RIGHTS;
		int* cdata = (int*) CMSG_DATA(cmsg);
		*cdata = fd;
		amount = sendmsg(client, &msg, 0);
		if ( amount < 0 )
			err(1, "client sendmsg");
		if ( amount != 1 )
			errx(1, "client sendmsg did not return 1");
		exit(0);
	}
	char x;
	iov.iov_base = &x;
	iov.iov_len = sizeof(x);
	amount = recvmsg(server, &msg, 0);
	if ( amount < 0 )
		err(1, "server recv");
	if ( amount != 1 )
		errx(1, "server recv did not return 1");
	if ( x != 'x' )
		errx(1, "server did not receive x");
	if ( msg.msg_flags & MSG_CTRUNC )
		errx(1, "MSG_CTRUNC");
	if ( msg.msg_flags != 0 )
		errx(1, "msg_flags != 0");
	if ( msg.msg_controllen == 0 )
		errx(1, "msg_controllen == 0");
	struct cmsghdr* cmsg = CMSG_FIRSTHDR(&msg);
	if ( !cmsg )
		errx(1, "CMSG_FIRSTHDR == NULL");
	if ( cmsg->cmsg_level != SOL_SOCKET )
		errx(1, "cmsg_level != SOL_SOCKET");
	if ( cmsg->cmsg_type != SCM_RIGHTS )
		errx(1, "cmsg_type != SCM_RIGHTS");
	if ( cmsg->cmsg_len != CMSG_LEN(sizeof(int)) )
		errx(1, "cmsg_len != CMSG_LEN(sizeof(int))");
	int* cdata = (int*) CMSG_DATA(cmsg);
	int got_fd = *cdata;
	if ( got_fd < 0 )
		errx(1, "got_fd < 0");
	struct stat got_st;
	if ( fstat(got_fd, &got_st) < 0 )
		err(1, "fstat");
	if ( got_st.st_ino != fp_st.st_ino)
		errx(1, "wrong st_ino");
	if ( got_st.st_dev != fp_st.st_dev )
		errx(1, "wrong st_dev");
	if ( CMSG_NXTHDR(&msg, cmsg) )
		errx(1, "CMSG_NXTHDR != NULL");
	// The test is supposed to exit 0.
	return 0;
}
