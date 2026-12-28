/* passwd, run by someone who leaves it few descriptors: it changes the password, or
   nothing at all (ADR-0093). */
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

int main(void) {
    char *args[3] = { "passwd", "me", NULL };
    char *envp[1] = { NULL };
    for (int left = 0; left < 4; left++) {
        int status = 0;
        fflush(stdout);
        if (fork() == 0) {
            int fd, last = -1;
            while ((fd = open("/dev/null", O_RDWR)) >= 0)
                last = fd;
            for (int i = 0; i < left; i++)
                close(last - i);
            execve("/bin/passwd", args, envp);
            _exit(127);
        }
        wait(&status);
        FILE *f = fopen("/etc/shadow", "r");
        char line[200];
        int lines = 0;
        while (fgets(line, sizeof line, f) != NULL)
            lines++;
        fclose(f);
        printf("%d left: %s, %d lines, %s\n", left, status == 0 ? "changed" : "failed", lines,
               access("/etc/shadow.new", F_OK) == 0 ? "a file stays" : "nothing stays");
    }
    return 0;
}
