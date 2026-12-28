/* passwd: changes a password:

       passwd [-d] [USER]

   Without a name it is that of who runs it, whose old password it asks for; root
   may change them all. -d takes the password away, so that none is asked for,
   which only root may do. The first password of root, which has ! until then, is
   chosen by whoever asks first: su does (ADR-0125). Passwords are kept in
   /etc/shadow, as something that cannot be turned back into them (ADR-0093). */
#include <crypt.h>
#include <errno.h>
#include <fcntl.h>
#include <pwd.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#define NEW "/etc/shadow.new"

/* What crypt makes of the password, with a salt that no other password has. It
   need not be secret, so the clock and the process do. */
static char *hidden(const char *password) {
    static const char letters[65] = "./0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    struct timespec t;
    clock_gettime(CLOCK_REALTIME, &t);
    unsigned long v = ((unsigned long)t.tv_sec * 1000000000ul + (unsigned long)t.tv_nsec) ^ (unsigned long)getpid() << 56;
    char setting[40];
    int n = sprintf(setting, "$5$rounds=1000$");
    for (int i = 0; i < 11; i++) {
        setting[n++] = letters[v % 64];
        v /= 64;
    }
    setting[n++] = '$';
    setting[n] = 0;
    return crypt(password, setting);
}

/* Writes /etc/shadow with hash as the password of name: a new file takes the
   place of the old one, so that there is always a whole one. Nobody may have
   changed what was there, old, while the new one was typed. */
static int change(const char *name, const char *old, const char *hash) {
    static char line[512];
    int fd = open(NEW, O_WRONLY | O_CREAT | O_EXCL, 0600);
    if (fd < 0) {
        if (errno == EEXIST)
            fprintf(stderr, "passwd: someone else changes a password; if not, remove %s\n", NEW);
        else
            perror("passwd: " NEW);
        return -1;
    }
    FILE *out = fdopen(fd, "w");
    FILE *in = fopen("/etc/shadow", "r");
    size_t n = strlen(name);
    int found = 0;
    int late = 0;
    /* Without the old file, which who runs this can cause, the others would be lost. */
    if (out == NULL || in == NULL) {
        perror("passwd: /etc/shadow");
        close(fd);
        unlink(NEW);
        return -1;
    }
    while (fgets(line, sizeof line, in) != NULL) {
        if (strncmp(line, name, n) != 0 || line[n] != ':') {
            fputs(line, out);
            continue;
        }
        char *rest = strchr(line + n + 1, ':');
        size_t m = rest != NULL ? (size_t)(rest - line) - n - 1 : 0;
        late = strlen(old) != m || strncmp(line + n + 1, old, m) != 0;
        fprintf(out, "%s:%s%s", name, hash, rest != NULL ? rest : ":::::::\n");
        found = 1;
    }
    int bad = ferror(in);
    fclose(in);
    if (!found)
        fprintf(out, "%s:%s:::::::\n", name, hash);
    if (late) {
        fclose(out);
        unlink(NEW);
        fprintf(stderr, "passwd: someone else changed it meanwhile\n");
        return -1;
    }
    bad = bad || fflush(out) != 0 || ferror(out) || fsync(fd) < 0;
    bad = fclose(out) != 0 || bad;
    if (bad || rename(NEW, "/etc/shadow") < 0) {
        perror("passwd: /etc/shadow");
        unlink(NEW);
        return -1;
    }
    return 0;
}

int main(int argc, char **argv) {
    /* Whoever runs this may have closed the first descriptors: no file of ours
       may take the place of the standard error. */
    int fd;
    while ((fd = open("/dev/null", O_RDWR)) >= 0 && fd <= 2) {
    }
    close(fd);
    int i = 1;
    int removes = i < argc && strcmp(argv[i], "-d") == 0;
    i += removes;
    if (argc - i > 1 || (i < argc && argv[i][0] == '-')) {
        fprintf(stderr, "usage: passwd [-d] [USER]\n");
        return 2;
    }
    struct passwd *me = getpwuid(getuid());
    static char name[256];
    if (i < argc || me != NULL)
        snprintf(name, sizeof name, "%s", i < argc ? argv[i] : me->pw_name);
    struct passwd *p = getpwnam_shadow(name);
    if (p == NULL) {
        fprintf(stderr, "passwd: %s: no such user\n", name);
        return 1;
    }
    int first = p->pw_uid == 0 && strcmp(p->pw_passwd, "!") == 0;
    if (getuid() != 0 && (removes || (p->pw_uid != getuid() && !first))) {
        fprintf(stderr, "passwd: only root may do that\n");
        return 1;
    }
    static char old[256], new[256];
    snprintf(old, sizeof old, "%s", p->pw_passwd);
    if (getuid() != 0 && old[0] != 0 && !first) {
        char *typed = getpass("Old password: ");
        if (typed == NULL || crypt_checkpass(typed, old) != 0) {
            sleep(1);
            fprintf(stderr, "passwd: that is not the password\n");
            return 1;
        }
    }
    if (!removes) {
        char *typed = getpass("New password: ");
        if (typed == NULL || typed[0] == 0) {
            fprintf(stderr, "passwd: nothing changes\n");
            return 1;
        }
        snprintf(new, sizeof new, "%s", typed);
        typed = getpass("The same again: ");
        if (typed == NULL || strcmp(typed, new) != 0) {
            fprintf(stderr, "passwd: they are not the same, and nothing changes\n");
            return 1;
        }
    }
    /* No signal leaves the new file half written. */
    sigset_t all;
    sigfillset(&all);
    sigprocmask(SIG_SETMASK, &all, NULL);
    umask(077);
    char *hash = removes ? "" : hidden(new);
    memset(new, 0, sizeof new);
    if (hash == NULL) {
        perror("passwd");
        return 1;
    }
    return change(name, old, hash) < 0 ? 1 : 0;
}
