/* <pwd.h>: the users of /etc/passwd (os/interface.md). */
#ifndef _PWD_H
#define _PWD_H
#include <sys/types.h>
struct passwd {
    char *pw_name;
    char *pw_passwd;
    uid_t pw_uid;
    gid_t pw_gid;
    char *pw_gecos;
    char *pw_dir;
    char *pw_shell;
};
struct passwd *getpwnam(const char *name);
struct passwd *getpwuid(uid_t uid);
struct passwd *getpwnam_shadow(const char *name);   /* of OpenBSD: with the password */
struct passwd *getpwent(void);
void setpwent(void);
void endpwent(void);
#endif
