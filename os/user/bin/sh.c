/* sh: the shell of Triune OS.

   It reads commands from standard input, one line at a time, and runs
   them. A line is a list of pipelines separated by ';', each optionally
   ending with '&'. A pipeline is commands joined by '|'. A command is
   words, quoted with '...' or "..." if they hold blanks, and the
   redirections '< file', '> file' and '>> file'. The built-ins are cd, exit
   and wait. At the end of input it exits with the status of the last
   command. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

#define MAXLINE 512
#define MAXWORDS 64
#define MAXCMDS 8

struct cmd {
    char *argv[MAXWORDS];
    int argc;
    char *in;
    char *out;
    int append;
};

static char line[MAXLINE];
static char words[MAXLINE * 2];
static int last_status;

/* The kinds of token. */
#define T_WORD 1
#define T_PIPE 2
#define T_LT 3
#define T_GT 4
#define T_GTGT 5
#define T_AMP 6
#define T_SEMI 7
#define T_END 8

static char *cursor;
static char *wpos;

/* The next token; a word is copied to the word store, unquoted. */
static int token(char **word) {
    while (*cursor == ' ' || *cursor == '\t')
        cursor++;
    char c = *cursor;
    if (c == 0 || c == '\n' || c == '#')
        return T_END;
    if (c == '|') {
        cursor++;
        return T_PIPE;
    }
    if (c == '<') {
        cursor++;
        return T_LT;
    }
    if (c == '>') {
        cursor++;
        if (*cursor == '>') {
            cursor++;
            return T_GTGT;
        }
        return T_GT;
    }
    if (c == '&') {
        cursor++;
        return T_AMP;
    }
    if (c == ';') {
        cursor++;
        return T_SEMI;
    }
    *word = wpos;
    while (*cursor && strchr(" \t\n|<>&;", *cursor) == NULL) {
        if (*cursor == '\'' || *cursor == '"') {
            char q = *cursor;
            cursor++;
            while (*cursor && *cursor != q) {
                *wpos = *cursor;
                wpos++;
                cursor++;
            }
            if (*cursor == q)
                cursor++;
        } else {
            *wpos = *cursor;
            wpos++;
            cursor++;
        }
    }
    *wpos = 0;
    wpos++;
    return T_WORD;
}

static void report(int pid, int status) {
    if (WIFSIGNALED(status)) {
        int sig = WTERMSIG(status);
        if (sig == 11)
            fprintf(stderr, "sh: process %d: segmentation fault\n", pid);
        else
            fprintf(stderr, "sh: process %d: killed by signal %d\n", pid, sig);
        last_status = 128 + sig;
    } else {
        last_status = WEXITSTATUS(status);
    }
}

/* Runs one command in a child: redirections, then exec. */
static void child(struct cmd *c) {
    if (c->in != NULL) {
        int fd = open(c->in, O_RDONLY);
        if (fd < 0) {
            fprintf(stderr, "sh: %s: %s\n", c->in, strerror(errno));
            _exit(1);
        }
        dup2(fd, 0);
        close(fd);
    }
    if (c->out != NULL) {
        int flags = O_WRONLY | O_CREAT | (c->append ? O_APPEND : O_TRUNC);
        int fd = open(c->out, flags);
        if (fd < 0) {
            fprintf(stderr, "sh: %s: %s\n", c->out, strerror(errno));
            _exit(1);
        }
        dup2(fd, 1);
        close(fd);
    }
    execvp(c->argv[0], c->argv);
    if (errno == ENOENT)
        fprintf(stderr, "sh: %s: command not found\n", c->argv[0]);
    else
        fprintf(stderr, "sh: %s: %s\n", c->argv[0], strerror(errno));
    _exit(127);
}

/* Runs a built-in. Returns 1 if the command was one. */
static int builtin(struct cmd *c) {
    char *name = c->argv[0];
    if (strcmp(name, "cd") == 0) {
        const char *dir = c->argc > 1 ? c->argv[1] : "/";
        if (chdir(dir) < 0) {
            fprintf(stderr, "sh: cd: %s: %s\n", dir, strerror(errno));
            last_status = 1;
        } else {
            last_status = 0;
        }
        return 1;
    }
    if (strcmp(name, "exit") == 0) {
        exit(c->argc > 1 ? atoi(c->argv[1]) : last_status);
    }
    if (strcmp(name, "wait") == 0) {
        int status;
        int pid;
        while ((pid = wait(&status)) > 0)
            report(pid, status);
        last_status = 0;
        return 1;
    }
    return 0;
}

/* Runs a pipeline of n commands; waits for it unless background. */
static void run(struct cmd *cmds, int n, int background) {
    if (n == 1 && !background && builtin(&cmds[0]))
        return;
    int pids[MAXCMDS];
    int in = -1;
    for (int i = 0; i < n; i++) {
        int fds[2];
        fds[0] = -1;
        fds[1] = -1;
        if (i + 1 < n && pipe(fds) < 0) {
            perror("sh: pipe");
            return;
        }
        int pid = fork();
        if (pid < 0) {
            perror("sh: fork");
            return;
        }
        if (pid == 0) {
            if (in >= 0) {
                dup2(in, 0);
                close(in);
            }
            if (fds[1] >= 0) {
                dup2(fds[1], 1);
                close(fds[1]);
                close(fds[0]);
            }
            child(&cmds[i]);
        }
        pids[i] = pid;
        if (in >= 0)
            close(in);
        if (fds[1] >= 0)
            close(fds[1]);
        in = fds[0];
    }
    if (background) {
        printf("[%d]\n", pids[n - 1]);
        return;
    }
    for (int i = 0; i < n; i++) {
        int status;
        if (waitpid(pids[i], &status, 0) == pids[i] && i == n - 1)
            report(pids[i], status);
    }
}

/* Parses and runs one line. */
static void execute(void) {
    cursor = line;
    wpos = words;
    struct cmd cmds[MAXCMDS];
    int n = 0;
    struct cmd *c = &cmds[0];
    memset(c, 0, sizeof *c);
    for (;;) {
        char *word = NULL;
        int t = token(&word);
        if (t == T_WORD) {
            if (c->argc < MAXWORDS - 1) {
                c->argv[c->argc] = word;
                c->argc++;
            }
            continue;
        }
        if (t == T_LT || t == T_GT || t == T_GTGT) {
            if (token(&word) != T_WORD) {
                fprintf(stderr, "sh: syntax error: a file name must follow < or >\n");
                last_status = 2;
                return;
            }
            if (t == T_LT) {
                c->in = word;
            } else {
                c->out = word;
                c->append = t == T_GTGT;
            }
            continue;
        }
        /* The end of a command: |, &, ; or the end of the line. */
        if (c->argc == 0) {
            if (t == T_END && n == 0)
                return;
            if (t == T_SEMI && n == 0)
                continue;
            fprintf(stderr, "sh: syntax error: a command is missing\n");
            last_status = 2;
            return;
        }
        c->argv[c->argc] = NULL;
        n++;
        if (t == T_PIPE) {
            if (n == MAXCMDS) {
                fprintf(stderr, "sh: too many commands in a pipeline\n");
                return;
            }
            c = &cmds[n];
            memset(c, 0, sizeof *c);
            continue;
        }
        run(cmds, n, t == T_AMP);
        if (t == T_END)
            return;
        n = 0;
        c = &cmds[0];
        memset(c, 0, sizeof *c);
    }
}

int main(void) {
    for (;;) {
        char cwd[128];
        if (getcwd(cwd, sizeof cwd) == NULL)
            strcpy(cwd, "?");
        printf("%s $ ", cwd);
        fflush(stdout);
        if (fgets(line, MAXLINE, stdin) == NULL) {
            printf("\n");
            return last_status;
        }
        execute();
        int status;
        int pid;
        while ((pid = waitpid(-1, &status, WNOHANG)) > 0)
            printf("[%d] done\n", pid);
    }
}
