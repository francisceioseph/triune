/* accounts.c: <pwd.h> and <grp.h>, and getpass. The users are the lines of /etc/passwd,
   name:password:uid:gid:about:home:shell, and the groups those of /etc/group,
   name:password:gid:members. A line that is not so is passed over. */
#include <errno.h>
#include <fcntl.h>
#include <grp.h>
#include <limits.h>
#include <pwd.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <termios.h>
#include <unistd.h>

#define FIELDS 7
#define MEMBERS 32
#define LINE 512                  /* the longest line, with its end */

static FILE *users, *groups;
static char user_line[LINE], group_line[LINE];
static struct passwd user;
static struct group group;
static char *members[MEMBERS + 1];

/* Cuts the next line of f with n fields into field, and gives 1; or gives 0 at
   the end of the file. */
static int fields_of(FILE *f, char *line, int size, char **field, int n) {
    while (fgets(line, size, f) != NULL) {
        size_t len = strlen(line);
        if (len == 0 || line[len - 1] != '\n') {
            /* Too long, or the last without its end: the rest goes with it. */
            int c = 0;
            while (len + 1 == (size_t)size && (c = fgetc(f)) != EOF && c != '\n') {
            }
            if (len + 1 == (size_t)size)
                continue;
        } else {
            line[len - 1] = 0;
        }
        int k = 0;
        field[k++] = line;
        for (char *s = line; *s != 0; s++) {
            if (*s == ':') {
                *s = 0;
                if (k < n)
                    field[k] = s + 1;
                k++;
            }
        }
        if (k == n && field[0][0] != 0)
            return 1;
    }
    return 0;
}

/* The number that s holds and nothing else: 1 if it is one. */
static int number(const char *s, unsigned int *out) {
    unsigned long v = 0;
    if (*s == 0)
        return 0;
    for (; *s != 0; s++) {
        if (*s < '0' || *s > '9')
            return 0;
        v = v * 10 + (unsigned long)(*s - '0');
        if (v > 4294967294ul)
            return 0;
    }
    *out = (unsigned int)v;
    return 1;
}

void setpwent(void) {
    endpwent();
}

void endpwent(void) {
    if (users != NULL)
        fclose(users);
    users = NULL;
}

/* The next user of file, whose text line keeps; 0 at the end. */
static int next_user(FILE *file, struct passwd *u, char *line, int size) {
    char *f[FIELDS];
    while (fields_of(file, line, size, f, 7)) {
        if (!number(f[2], &u->pw_uid) || !number(f[3], &u->pw_gid))
            continue;
        u->pw_name = f[0];
        u->pw_passwd = f[1];
        u->pw_gecos = f[4];
        u->pw_dir = f[5];
        u->pw_shell = f[6];
        return 1;
    }
    return 0;
}

struct passwd *getpwent(void) {
    if (users == NULL)
        users = fopen("/etc/passwd", "r");
    if (users == NULL)
        return NULL;
    return next_user(users, &user, user_line, sizeof user_line) ? &user : NULL;
}

/* The user of that name, or of that number if name is NULL, in what the caller
   gives. buf must have room for the longest line. */
static int user_in(const char *name, uid_t uid, struct passwd *u, char *buf, size_t size,
                   struct passwd **result) {
    int before = errno;
    *result = NULL;
    if (size < LINE)
        return ERANGE;
    FILE *f = fopen("/etc/passwd", "r");
    if (f == NULL) {
        int e = errno;
        errno = before;
        return e == ENOENT ? 0 : e;
    }
    while (*result == NULL && next_user(f, u, buf, LINE)) {
        if (name != NULL ? strcmp(u->pw_name, name) == 0 : u->pw_uid == uid)
            *result = u;
    }
    fclose(f);
    errno = before;
    return 0;
}

int getpwnam_r(const char *name, struct passwd *u, char *buf, size_t size,
               struct passwd **result) {
    return user_in(name, 0, u, buf, size, result);
}

int getpwuid_r(uid_t uid, struct passwd *u, char *buf, size_t size, struct passwd **result) {
    return user_in(NULL, uid, u, buf, size, result);
}

struct passwd *getpwnam(const char *name) {
    struct passwd *p;
    setpwent();
    while ((p = getpwent()) != NULL && strcmp(p->pw_name, name) != 0) {
    }
    endpwent();
    return p;
}

/* As getpwnam, with what /etc/shadow has as the password if /etc/passwd says x;
   "*", which nothing matches, if it cannot be found or read. */
struct passwd *getpwnam_shadow(const char *name) {
    static char line[512];
    struct passwd *p = getpwnam(name);
    if (p == NULL || strcmp(p->pw_passwd, "x") != 0)
        return p;
    p->pw_passwd = "*";
    FILE *f = fopen("/etc/shadow", "r");
    char *field[9];
    while (f != NULL && fields_of(f, line, sizeof line, field, 9)) {
        if (strcmp(field[0], name) == 0) {
            p->pw_passwd = field[1];
            break;
        }
    }
    if (f != NULL)
        fclose(f);
    return p;
}

/* Asks for a password on the terminal, which does not show it. */
char *getpass(const char *prompt) {
    static char typed[257];
    struct termios before, quiet;
    int tty = open("/dev/tty", O_RDWR | O_CLOEXEC);
    int in = tty < 0 ? 0 : tty;
    int out = tty < 0 ? 2 : tty;
    int shows = tcgetattr(in, &before) == 0;
    if (shows) {
        quiet = before;
        quiet.c_lflag &= ~(tcflag_t)(ECHO | ISIG);
        quiet.c_lflag |= ICANON;
        tcsetattr(in, TCSAFLUSH, &quiet);
    }
    write(out, prompt, strlen(prompt));
    int n = 0;
    char c = 0;
    long got;
    while ((got = read(in, &c, 1)) == 1 && c != '\n') {
        if (n < 256)
            typed[n++] = c;
    }
    typed[n] = 0;
    if (shows) {
        tcsetattr(in, TCSANOW, &before);
        write(out, "\n", 1);
    }
    if (tty >= 0)
        close(tty);
    return got <= 0 && n == 0 ? NULL : typed;
}

struct passwd *getpwuid(uid_t uid) {
    struct passwd *p;
    setpwent();
    while ((p = getpwent()) != NULL && p->pw_uid != uid) {
    }
    endpwent();
    return p;
}

void setgrent(void) {
    endgrent();
}

void endgrent(void) {
    if (groups != NULL)
        fclose(groups);
    groups = NULL;
}

/* The next group of file, whose text line keeps, and list who is in it; 0 at the
   end. */
static int next_group(FILE *file, struct group *g, char **list, char *line, int size) {
    char *f[FIELDS];
    while (fields_of(file, line, size, f, 4)) {
        if (!number(f[2], &g->gr_gid))
            continue;
        g->gr_name = f[0];
        g->gr_passwd = f[1];
        g->gr_mem = list;
        int n = 0;
        for (char *s = f[3]; *s != 0 && n < MEMBERS;) {
            list[n++] = s;
            char *end = strchr(s, ',');
            if (end == NULL)
                break;
            *end = 0;
            s = end + 1;
        }
        list[n] = NULL;
        return 1;
    }
    return 0;
}

struct group *getgrent(void) {
    if (groups == NULL)
        groups = fopen("/etc/group", "r");
    if (groups == NULL)
        return NULL;
    return next_group(groups, &group, members, group_line, sizeof group_line) ? &group : NULL;
}

/* As user_in: the list of members comes first in buf, at a multiple of its
   alignment, then the text. */
static int group_in(const char *name, gid_t gid, struct group *g, char *buf, size_t size,
                    struct group **result) {
    int before = errno;
    size_t skip = (24 - (size_t)buf % 24) % 24;
    size_t list = (MEMBERS + 1) * sizeof(char *);
    *result = NULL;
    if (size < skip + list + LINE)
        return ERANGE;
    FILE *f = fopen("/etc/group", "r");
    if (f == NULL) {
        int e = errno;
        errno = before;
        return e == ENOENT ? 0 : e;
    }
    while (*result == NULL && next_group(f, g, (char **)(buf + skip), buf + skip + list, LINE)) {
        if (name != NULL ? strcmp(g->gr_name, name) == 0 : g->gr_gid == gid)
            *result = g;
    }
    fclose(f);
    errno = before;
    return 0;
}

int getgrnam_r(const char *name, struct group *g, char *buf, size_t size,
               struct group **result) {
    return group_in(name, 0, g, buf, size, result);
}

int getgrgid_r(gid_t gid, struct group *g, char *buf, size_t size, struct group **result) {
    return group_in(NULL, gid, g, buf, size, result);
}

struct group *getgrnam(const char *name) {
    struct group *g;
    setgrent();
    while ((g = getgrent()) != NULL && strcmp(g->gr_name, name) != 0) {
    }
    endgrent();
    return g;
}

struct group *getgrgid(gid_t gid) {
    struct group *g;
    setgrent();
    while ((g = getgrent()) != NULL && g->gr_gid != gid) {
    }
    endgrent();
    return g;
}

int getgrouplist(const char *name, gid_t gid, gid_t *list, int *count) {
    int n = 0;
    struct group *g;
    if (n < *count)
        list[n] = gid;
    n++;
    setgrent();
    while ((g = getgrent()) != NULL) {
        char **m = g->gr_mem;
        while (*m != NULL && strcmp(*m, name) != 0)
            m++;
        if (*m == NULL || g->gr_gid == gid)
            continue;
        if (n < *count)
            list[n] = g->gr_gid;
        n++;
    }
    endgrent();
    int fits = n <= *count;
    *count = n;
    return fits ? n : -1;
}

/* Groups past NGROUPS_MAX are left out. */
int initgroups(const char *name, gid_t gid) {
    gid_t list[NGROUPS_MAX];
    int n = NGROUPS_MAX;
    getgrouplist(name, gid, list, &n);
    return setgroups((size_t)(n < NGROUPS_MAX ? n : NGROUPS_MAX), list);
}

/* Who the session is of: there is no list of sessions, so the real user. */
int getlogin_r(char *name, size_t n) {
    struct passwd u, *found;
    char buf[1024];
    int e = getpwuid_r(getuid(), &u, buf, sizeof buf, &found);
    if (e == 0 && found == NULL)
        e = ENXIO;
    return e != 0 ? e : strlcpy(name, u.pw_name, n) >= n ? ERANGE : 0;
}

char *getlogin(void) {
    static char name[LOGIN_NAME_MAX];
    int e = getlogin_r(name, sizeof name);
    if (e != 0)
        errno = e;
    return e != 0 ? NULL : name;
}
