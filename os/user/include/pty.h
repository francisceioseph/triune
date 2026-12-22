/* <pty.h>: a pseudo-terminal in one call, as in Linux and the BSDs. */
#ifndef _PTY_H
#define _PTY_H
#include <sys/ioctl.h>
#include <sys/types.h>
#include <termios.h>
/* name, if it is not NULL, gets the slave's path, of at most 32 octets. The
   master closes when a program runs. */
int openpty(int *master, int *slave, char *name, const struct termios *t, const struct winsize *size);
pid_t forkpty(int *master, char *name, const struct termios *t, const struct winsize *size);
int login_tty(int slave);
#endif
