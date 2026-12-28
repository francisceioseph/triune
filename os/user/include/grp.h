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
/* Those of a process: only root may set them. */
int setgroups(size_t size, const gid_t *list);
/* The groups that name is in, and gid, in list, which has room for *count. *count
   becomes how many there are; -1 if that is more. */
int getgrouplist(const char *name, gid_t gid, gid_t *list, int *count);
int initgroups(const char *name, gid_t gid);
struct group *getgrent(void);
void setgrent(void);
void endgrent(void);
#endif
