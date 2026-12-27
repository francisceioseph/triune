/* <grp.h>: the groups of /etc/group (os/interface.md). */
#ifndef _GRP_H
#define _GRP_H
#include <stddef.h>
#include <sys/types.h>
struct group {
    char *gr_name;
    char *gr_passwd;
    gid_t gr_gid;
    char **gr_mem;
};
struct group *getgrnam(const char *name);
struct group *getgrgid(gid_t gid);
int getgrnam_r(const char *name, struct group *g, char *buf, size_t size,
               struct group **result);
int getgrgid_r(gid_t gid, struct group *g, char *buf, size_t size, struct group **result);
struct group *getgrent(void);
void setgrent(void);
void endgrent(void);
#endif
