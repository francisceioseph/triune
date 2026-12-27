/* <pwd.h>: the users of /etc/passwd (os/interface.md). */
#ifndef _PWD_H
#define _PWD_H
#include <stddef.h>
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
/* These put what they find in *u and buf, for programs with threads; *result is u, or
   NULL if there is none. They return an error number. */
int getpwnam_r(const char *name, struct passwd *u, char *buf, size_t size,
               struct passwd **result);
int getpwuid_r(uid_t uid, struct passwd *u, char *buf, size_t size, struct passwd **result);
struct passwd *getpwent(void);
void setpwent(void);
void endpwent(void);
#endif
