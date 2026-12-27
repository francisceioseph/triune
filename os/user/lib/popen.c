/* popen.c: a stream to or from a command of the shell. */
#include <errno.h>
#include <fcntl.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>
#include "thread.h"

extern char **environ;

struct command {
    FILE *stream;
    pid_t pid;
    struct command *next;
};

static struct command *commands;
static word commands_lock;

FILE *popen(const char *command, const char *mode) {
    int reads = mode[0] == 'r';
    if ((!reads && mode[0] != 'w') || (mode[1] != 0 && strcmp(mode + 1, "e") != 0)) {
        errno = EINVAL;
        return NULL;
    }
    struct command *c = malloc(sizeof *c);
    int ends[2];
    if (c == NULL)
        return NULL;
    /* The commands that come later do not get these ends, or a reader would
       wait for its end of file until they are over. */
    if (pipe2(ends, O_CLOEXEC) < 0) {
        free(c);
        return NULL;
    }
    int ours = ends[!reads];
    int theirs = ends[reads];
    c->stream = fdopen(ours, reads ? "r" : "w");
    if (c->stream == NULL) {
        close(ours);
        close(theirs);
        free(c);
        return NULL;
    }
    /* If the program has no standard input or output, the end may be in its
       place already, and must only stay open in the command. */
    if (theirs == reads)
        fcntl(theirs, F_SETFD, 0);
    char *const argv[] = { "sh", "-c", (char *)command, NULL };
    posix_spawn_file_actions_t actions;
    posix_spawn_file_actions_init(&actions);
    int e = posix_spawn_file_actions_adddup2(&actions, theirs, reads);
    if (e == 0)
        e = posix_spawn(&c->pid, "/bin/sh", &actions, NULL, argv, environ);
    posix_spawn_file_actions_destroy(&actions);
    close(theirs);
    if (e != 0) {
        fclose(c->stream);
        free(c);
        errno = e;
        return NULL;
    }
    HOLD(commands_lock);
    c->next = commands;
    commands = c;
    RELEASE(commands_lock);
    return c->stream;
}

int pclose(FILE *stream) {
    HOLD(commands_lock);
    struct command **at = &commands;
    while (*at && (*at)->stream != stream)
        at = &(*at)->next;
    struct command *c = *at;
    if (c != NULL)
        *at = c->next;
    RELEASE(commands_lock);
    if (c == NULL) {
        errno = ECHILD;
        return -1;
    }
    pid_t pid = c->pid;
    int status;
    free(c);
    fclose(stream);
    while (waitpid(pid, &status, 0) < 0) {
        if (errno != EINTR)
            return -1;
    }
    return status;
}
