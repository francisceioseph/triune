/* accounts.c: <pwd.h> and <grp.h>, and getpass. The users are the lines of /etc/passwd,
   name:password:uid:gid:about:home:shell, and the groups those of /etc/group,
   name:password:gid:members. A line that is not so is passed over. */
#include <fcntl.h>
#include <grp.h>
#include <pwd.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <termios.h>
#include <unistd.h>

#define FIELDS 7
#define MEMBERS 32

static FILE *users, *groups;
static char user_line[512], group_line[512];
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

struct passwd *getpwent(void) {
    char *f[FIELDS];
    if (users == NULL)
        users = fopen("/etc/passwd", "r");
    if (users == NULL)
        return NULL;
    while (fields_of(users, user_line, sizeof user_line, f, 7)) {
        if (!number(f[2], &user.pw_uid) || !number(f[3], &user.pw_gid))
            continue;
        user.pw_name = f[0];
        user.pw_passwd = f[1];
        user.pw_gecos = f[4];
        user.pw_dir = f[5];
        user.pw_shell = f[6];
        return &user;
    }
    return NULL;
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

struct group *getgrent(void) {
    char *f[FIELDS];
    if (groups == NULL)
        groups = fopen("/etc/group", "r");
    if (groups == NULL)
        return NULL;
    while (fields_of(groups, group_line, sizeof group_line, f, 4)) {
        if (!number(f[2], &group.gr_gid))
            continue;
        group.gr_name = f[0];
        group.gr_passwd = f[1];
        group.gr_mem = members;
        int n = 0;
        for (char *s = f[3]; *s != 0 && n < MEMBERS;) {
            members[n++] = s;
            char *end = strchr(s, ',');
            if (end == NULL)
                break;
            *end = 0;
            s = end + 1;
        }
        members[n] = NULL;
        return &group;
    }
    return NULL;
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
