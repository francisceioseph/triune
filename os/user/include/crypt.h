/* <crypt.h>: crypt, which is in <unistd.h> of POSIX too (ADR-0093). */
#ifndef _CRYPT_H
#define _CRYPT_H
char *crypt(const char *key, const char *setting);
int crypt_checkpass(const char *password, const char *hash);   /* of OpenBSD */
#endif
