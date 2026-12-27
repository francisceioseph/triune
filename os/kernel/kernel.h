/* kernel.h: the declarations shared by every module of the Triune OS
   kernel (ADR-0028). The kernel is written in Tri-C: addresses, page
   numbers and counts are __tword values, held in one register each; plain
   int appears only where C's binary semantics are wanted, such as the
   flags of openat. */
#ifndef KERNEL_H
#define KERNEL_H

typedef __tword word;
typedef __tryte tryte;

#define NULL ((void *)0)

/* Sizes and limits. */
#define PAGE 2187                 /* trytes in a page and in a block (spec §8.2) */
#define NPROC 32                  /* processes */
#define NHART 9                   /* harts (spec §9.6) */
#define NOFILE 32                 /* open files per process */
#define NFILE 128                 /* open files in the system */
/* Inodes in memory: one for each open file, one for the working directory
   of each process, one for each object, and some for the call that runs.
   Calls about files sleep only for the disk, and no other goes on meanwhile
   (ADR-0087). So only one runs, and it holds at most six: the table cannot
   fill (ADR-0077). */
#define NSOCK 64                  /* sockets */
#define SOCKPATH 108              /* octets of a socket's name */
#define NINODE (NFILE + NPROC + NOBJECT + NSOCK + 12)
#define NSPACE (NPROC + 1)        /* address spaces: execve makes one before it frees one */
#define NREGION 48                /* regions of an address space */
#define NOBJECT 81                /* programs with pages in memory, and mappings that
                                     processes share */
#define EXEC_HEADER 168           /* octets of an executable's header (spec §12.6) */
#define SEGMENTS 3                /* of an executable: text, constants and data */
#define LOGSIZE 54                /* blocks of the journal, without its header */
#define OPBLOCKS 27               /* the most that one step of a call changes */
#define OPDATA 12                 /* of which a write fills with data */
#define NBUF 81                   /* blocks in the cache: more than LOGSIZE */
#define REALS 52                  /* words of the 26 registers of real numbers */
#define KSTACK 6552               /* trytes of kernel stack per process, a multiple of 24 */
#define ARG_MAX 8192              /* octets of execve's strings, with their 0s, and of
                                     the pointers to them (ADR-0074) */
#define MAXPATH 1024              /* octets in a path, with its 0 */
#define QUANTUM 20000             /* ticks between preemptions */

/* The user half of an address space (ADR-0028). */
#define USER_BASE 0h3000000       /* 1 162 261 467: where programs are linked */
#define STACK_TOP 0h4000000       /* 1 549 681 956: the top of the user stack */
#define BRK_TOP 0h3400000         /* 1 219 657 095: the heap stays below */
#define MMAP_LOW 0h3700000        /* 1 262 703 816: mmap gives addresses from here on */
#define MMAP_HIGH (STACK_LOW - PAGE)
#define STACK_LOW (STACK_TOP - 243 * PAGE) /* how far down it may grow; the page under
                                     it is never mapped (ADR-0081) */

/* Page-table entries (spec §8.5): 9 × the page's address + the flags. */
#define PTE_V 1
#define PTE_R 3
#define PTE_W 9
#define PTE_X 27
#define PTE_U 81
#define PTE_A 729
#define PTE_D 2187
#define PTE_KERNEL 2956           /* V R W X A D: the kernel half, one superpage */
#define PTE_TEXT 841              /* V R X U A */
#define PTE_DATA 3010             /* V R W U A D */
#define PTE_READ 814              /* V R U A: data that others hold too, or only read */
#define PTE_HELD 733              /* V R A: a page that the program may not touch now */
#define SATP_MODE 0h900000000     /* t26 = 1: 3^26 = 2541865828329 */

/* Linux error values (ADR-0028). */
#define EPERM 1
#define ENOENT 2
#define ESRCH 3
#define EINTR 4
#define EIO 5
#define ENXIO 6
#define E2BIG 7
#define ENOEXEC 8
#define EBADF 9
#define ECHILD 10
#define EAGAIN 11
#define ENOMEM 12
#define EACCES 13
#define EFAULT 14
#define ENODEV 19
#define EEXIST 17
#define ENOTDIR 20
#define EISDIR 21
#define EINVAL 22
#define ENFILE 23
#define EMFILE 24
#define ENOTTY 25
#define ETXTBSY 26
#define EFBIG 27
#define ENOSPC 28
#define ESPIPE 29
#define EPIPE 32
#define ERANGE 34
#define ENAMETOOLONG 36
#define ELOOP 40
#define ENOSYS 38
#define ENOTEMPTY 39
#define ENOTSOCK 88
#define ENOPROTOOPT 92
#define EPROTONOSUPPORT 93
#define ESOCKTNOSUPPORT 94
#define ENOTSUP 95
#define EOPNOTSUPP 95
#define EAFNOSUPPORT 97
#define EADDRINUSE 98
#define EISCONN 106
#define ENOTCONN 107
#define ETOOMANYREFS 109
#define ECONNREFUSED 111
/* What a call returns inside the kernel when a signal woke it: it starts again
   if no handler runs, or, with ERESTART, if the handler has SA_RESTART
   (ADR-0088). The program sees EINTR. */
#define ERESTART 512
#define ERESTARTNOHAND 514

/* start.s: registers, firmware calls and the context switch. */
struct context {
    word ra, sp, s0, s1, s2, s3, s4, s5, s6, s7, s8, s9;
};
struct trapframe {
    word kernel_sp, epc;
    word ra, sp, gp, tp, a0, a1, a2, a3, a4, a5, t0, t1, t2;
    word s0, s1, s2, s3, s4, s5, s6, s7, s8, s9, t3, t4, t5;
    word kernel_tp;
};
void swtch(struct context *old, struct context *new);
void userret(struct trapframe *tf);
void uservec(void);
void kernelvec(void);
word reals_state(void);
void reals_store(word *at);
void reals_load(const word *at);
void reals_drop(void);
word r_scause(void);
word r_stval(void);
word r_sepc(void);
void w_sepc(word v);
void w_stvec(word v);
void w_sscratch(word v);
void w_sstatus(word v);
void w_satp(word v);
void sfence(void);
void w_sie(word v);
void intr_on(void);
void intr_off(void);
void wfi(void);
struct hart;
struct hart *myhart(void);
void w_tp(struct hart *h);
void clear_call(void);
void hart_entry(void);
word atomic_add(word *at, word n);
word sbi_harts(void);
word sbi_start_hart(word hart, word entry, word value);
word sbi_call_hart(word hart);
void sbi_fence(void);
void sbi_set_timer(word t);
word sbi_time(void);
_Noreturn void sbi_exit(word status);
extern char kernel_end[];

/* printf.c */
void kputc(word c);
void kputs(const char *s);
void kputnum(word v);
_Noreturn void panic(const char *s);

/* string.c: copies of trytes, which hold any value. */
void memmove_t(tryte *dst, const tryte *src, word n);
void memset_t(tryte *dst, word v, word n);
word strlen_k(const char *s);
word strncmp_k(const char *a, const char *b, word n);
void strncpy_k(char *dst, const char *src, word n);

/* kalloc.c */
void kinit(word start, word end);
word kalloc(void);
word kalloc_raw(void);
void kfree(word pa);
void kshare(word pa);
word kholders(word pa);
word kcommit(word n);
void kuncommit(word n);
void kseal(void);
word kfree_pages(void);
word ktotal(void);

/* vm.c */
word kvm_satp(void);
void kvminit(void);
word *walk(word root, word va, word alloc);
word uvmcreate(void);
void uvmfree(word root);
word satp_of(word root);
struct space;
word copyout(struct space *s, word dst, const tryte *src, word n);
word copyin(struct space *s, tryte *dst, word src, word n);
word copyinstr(struct space *s, char *dst, word src, word max);

/* space.c */
struct object;
struct inode;
struct region {
    word start, end;              /* addresses of whole pages */
    word flags;                   /* PTE_TEXT, PTE_READ, PTE_DATA or PTE_HELD */
    struct object *object;        /* where its pages come from, or NULL for zeros */
    word first;                   /* the object's page at start */
    word shared;                  /* writes go to the object, and not to a copy */
    word may_write;               /* mprotect may allow writing */
    word owned;                   /* a copy of each page is promised */
};
struct space {
    word ref;                     /* the processes that use it */
    word root;                    /* the root page table's address */
    word brk;                     /* the end of the heap */
    word heap_base;               /* where the heap began: the data segment's end */
    word regions;
    struct region region[NREGION];/* in the order of their addresses */
};
#define ACCESS_READ 0
#define ACCESS_WRITE 1
#define ACCESS_FETCH 2
struct space *space_new(void);
struct space *space_fork(struct space *s);
void space_put(struct space *s);
struct region region_of_zeros(word start, word end);
word space_free(struct space *s, word start, word end);
word space_add(struct space *s, const struct region *r);
word space_fault(struct space *s, word va, word access);
word space_page(struct space *s, word va, word access);
word space_brk(struct space *s, word want);
word space_unmap(struct space *s, word start, word end);
word space_room(struct space *s, word n);
word space_size(struct space *s);
word space_protect(struct space *s, word start, word end, word flags);
word space_sync(struct space *s, word start, word end);
void space_forget(struct object *o, word first);

/* object.c */
struct object *object_program(struct inode *ip, const word size[SEGMENTS]);
struct object *object_file(struct inode *ip, word end);
struct object *object_memory(word n);
void object_hold(struct object *o);
void object_put(struct object *o);
word object_page(struct object *o, word k, word *err);
word object_write(struct object *o, word k);
void object_may_write(struct object *o);
word object_writing(struct inode *ip);
word object_sync(struct object *o, word first, word n);
word object_at(struct inode *ip, word k);
void object_truncate(struct inode *ip, word size);
word object_reclaim(void);
word object_idle(void);
word object_busy(word inum);
void object_forget(word inum);

/* hart.c */
struct proc;
struct hart {
    word number;
    word stack;                   /* the top of the stack of its scheduler */
    struct proc *proc;            /* what it runs, or NULL */
    struct context scheduler;
    word mark;                    /* until when its time is given out */
    word idle;                    /* it waits for an interrupt, and no one called it */
    struct proc *reals;           /* whose real numbers its registers hold, or NULL */
};
word hart_count(void);
struct hart *hart_at(word i);
word hartinit(word start);
void hartstart(void);
_Noreturn void hart_main(void);
void kernel_lock(void);
void kernel_unlock(void);
word hart_wake_idle(void);
void hart_wake(struct proc *p);
void hart_poke(struct proc *p);
void sfence_all(void);

/* proc.c */
#define UNUSED 0
#define USED 1
#define SLEEPING 2
#define RUNNABLE 3
#define RUNNING 4
#define ZOMBIE 5
#define STOPPED 6
struct file;
struct inode;
#define NSIG 32                   /* signals 1 … 31 */
struct proc {
    word state, pid, xstate, chan_set;
    void *chan;
    struct proc *parent;
    struct space *space;
    word in_kernel;               /* it stopped in the middle of a call or a fault */
    word borrows;                 /* it runs in its parent's memory, which waits */
    word minflt, majflt;          /* faults that gave a page, without and with the disk */
    word cminflt, cmajflt;        /* those of the children waited for, and theirs */
    word cpu, ccpu;               /* the ticks that it ran, and its children's as above */
    word born;                    /* when it began, in ticks */
    word kstack_top;
    struct trapframe tf;
    struct context ctx;
    struct hart *hart;            /* where it runs, or ran last */
    word rests;                   /* in nanosleep: until when */
    word nice;                    /* −20 … 19: how little it wants the processor */
    word claim;                   /* the time that it had, more for a nice one */
    word reals;                   /* it uses the registers of real numbers, */
    word real[REALS];             /* which are here when they are not in the machine */
    struct file *ofile[NOFILE];
    char cloexec[NOFILE];         /* close it when a program runs */
    struct inode *cwd;
    char name[16];
    word pgid, sid;               /* the process group and the session */
    word ran;                     /* it has run a program since the fork */
    word stopped;                 /* news for wait4: the signal that stopped it, −1 if it
                                     goes on again, or 0 */
    word first;                   /* a0 of the call that runs, to start it again */
    word again;                   /* −1 × what the call returned, if ERESTART… */
    word resumed;                 /* the call that runs was started again, */
    word until;                   /* and waits until this tick */
    word sigcode[NSIG], sigfrom[NSIG], siguser[NSIG], sigvalue[NSIG]; /* of siginfo_t */
    word sigpending, sigblocked;  /* sets of signals: digit s − 1 is signal s */
    word sigsaved, sigsuspended;  /* the blocked set rt_sigsuspend replaced */
    word altstack, altsize;       /* where handlers with SA_ONSTACK run; altsize 0 for none */
    word sighandler[NSIG], sigflags[NSIG], sigrestorer[NSIG], sigmask[NSIG];
    word alarm;                   /* when SIGALRM is due, in ticks, or 0 */
    word uid, euid, suid;         /* the real, effective and saved user */
    word gid, egid, sgid;
    word umask;
};
struct proc *myproc(void);
void procinit(void);
struct proc *allocproc(void);
void freeproc(struct proc *p);
void userinit(void);
_Noreturn void scheduler(void);
void sched(void);
void yield(void);
void enter_kernel(void);
void leave_kernel(void);
#define CLAIM_QUANTUM (729 * QUANTUM) /* a turn of a process that is not nice */
void sleep(void *chan);
void make_ready(struct proc *p);
word proc_claim(struct proc *p);
void proc_hurry(struct proc *p);
word outranked(void);
void wakeup(void *chan);
word kfork(word borrow, word stack);
void give_back(struct proc *p);
_Noreturn void kexit(word status);
word kwait(word pid, word status_addr, word options);
word proc_count(void);
word proc_ticks(struct proc *p);
word proc_table(word dst, word n, word *off);
word kkill(word pid, word sig);
extern word proc_top;
struct proc *proc_at(word i);

/* reals.c */
word reals_begin(struct proc *p, word w);
void reals_leave(struct proc *p);
void reals_forget(struct proc *p);
word reals_enter(struct proc *p);

/* signal.c */
word interrupted(struct proc *p);
void signal_send(struct proc *p, word s);
void signal_child(struct proc *p, word code, word status);
word orphaned(word pgid, word sid);
word group_in(word pgid, word sid);
word signal_refused(struct proc *p, word s);
word start_again(struct proc *p, word deadline);
word signal_group(word pgid, word s);
void signal_process(word pid, word s);
word signal_killed(struct proc *p);
void signal_reset(struct proc *p);
void signal_fork(struct proc *from, struct proc *to);
void signal_exec(struct proc *p);
word signal_suspend(word addr, word size);
void signal_resume(void);
word signal_waits(struct proc *p);
void signal_deliver(struct proc *p);
void signal_tick(void);
void signal_pipe(void);
word signal_fault(struct proc *p, word s, word address);

/* Major numbers of the devices (os/interface.md §3). */
#define CONSOLE_MAJOR 1
#define SCREEN_MAJOR 2
#define POINTER_MAJOR 3
#define NULL_MAJOR 4
#define TTY_MAJOR 5               /* the terminal of the session */
#define PTMX_MAJOR 6              /* a new pseudo-terminal, from its master */
#define PTS_MAJOR 7               /* the slave whose number is the minor one */
#define PROCESSES_MAJOR 8         /* a line of text for each process (ADR-0092) */

/* trap.c: the sources of the interrupt controller that the kernel
   enables (spec §9.8): trit n of ENABLE for source n. */
#define SOURCE_CONSOLE 3          /* source 1: 0t10 */
#define SOURCE_DISK 9             /* source 2: 0t100 */
#define SOURCE_POINTER 27         /* source 3: 0t1000 */
void source_enable(word source, word on);
void trapinit(void);
_Noreturn void usertrapret(void);
void usertrap(void);
void kerneltrap(void);

/* syscall.c */
void syscall(void);
word arg(word n);
word fetchstr(word addr, char *buf, word max);

/* exec.c */
word kexec(const char *path, const char *strs, word used, word argc, word envc);

/* screen.c: the screen and the pointer (ADR-0055). */
#define SCREEN_SIZE 0x7401        /* ioctl: the width and the height */
#define SCREEN_CURSOR 0x7402      /* ioctl: the cursor's hot spot and mask */
word screen_reserve(word ram_end);
void screeninit(void);
word screenwrite(word src, word n);
word screenioctl(word request, word arg);
void pointerintr(void);
word pointer_readable(void);
word pointerread(word dst, word n, word nonblock);
/* poll.c */
void pollwake(void);
/* console.c */
void consoleinit(void);
void consoleintr(void);
void consoletick(void);

/* tty.c */
#define NPTY 8
struct tty;
void ttyinit(void);
struct tty *tty_console(void);
struct tty *tty_mine(void);
word tty_number(word sid);
void tty_resize(struct tty *t, word rows, word columns);
void tty_tick(void);
void tty_hangup(word sid);
word tty_full(struct tty *t);
void tty_end(struct tty *t);
void tty_input(struct tty *t, word c);
void tty_opened(struct tty *t, word noctty);
void tty_close(struct tty *t, word master);
word tty_readable(struct tty *t);
word tty_writable(struct tty *t);
word tty_read(struct tty *t, word dst, word n, word nonblock);
word tty_write(struct tty *t, word src, word n, word nonblock);
word tty_ioctl(struct tty *t, word request, word arg);
struct tty *pty_new(word *err);
struct tty *pty_slave(word n, word *err);
word pty_over(struct tty *t);
word pty_readable(struct tty *t);
word pty_writable(struct tty *t);
word pty_read(struct tty *t, word dst, word n, word nonblock);
word pty_write(struct tty *t, word src, word n, word nonblock);
word pty_ioctl(struct tty *t, word request, word arg);

/* disk.c */
word disk_rw(word block, word pa, word write);
extern struct proc *disk_waiter;
void diskintr(void);
word disk_blocks(void);

/* bio.c */
struct buf {
    word valid, refcnt, blockno;
    word logged;                  /* whether the open transaction has it */
    word data;                    /* the address of the buffer's page */
    struct buf *prev, *next;
};
void binit(void);
struct buf *bread(word blockno);
void brelse(struct buf *b);

/* log.c */
void loginit(word logstart, word size);
word begin_op(void);
void end_op(void);
void bwrite(struct buf *b);
word log_commit(void);
void log_tick(void);

/* time.c */
void clockinit(void);
word now_seconds(void);
word clock_frequency(void);
void clocktick(void);
word timespec_ticks(word addr, word *ticks);

/* fs.c */
#define T_DIR 1
#define T_FILE 2
#define T_DEV 3
#define T_LINK 4                  /* a symbolic link: its data is the target */
#define T_SOCKET 5                /* the name of a socket */
#define DIRSIZ 255                /* octets of a name */
#define NDIRECT 12
#define ROOTINO 1                 /* the root directory's inode */
#define NINDIRECT 729
/* Blocks of the largest file, and pages of a file that can be mapped. */
#define MAXFILE (NDIRECT + NINDIRECT + NINDIRECT * NINDIRECT)
#define MAXMAP 6561
struct inode {
    word inum, ref, valid;
    word type, major, minor, nlink, size;
    word mode, uid, gid;
    word atime, mtime, ctime;     /* seconds since 1970 */
    word addrs[NDIRECT + 2];
    struct object *mapped;        /* the pages of it that are mapped, or NULL */
};
void fsinit(void);
struct inode *iget(word inum);
struct inode *idup(struct inode *ip);
word ilock(struct inode *ip);
void iput(struct inode *ip);
word iupdate(struct inode *ip);
struct inode *ialloc(word type, word *err);
void itrunc(struct inode *ip);
word itruncate(struct inode *ip, word size);
word iblock(struct inode *ip, word k);
word iwriteback(struct inode *ip, word k, const tryte *page, word n);
word diradd(struct inode *dp, const char *name, word inum);
word dirset(struct inode *dp, word off, word inum);
word dirremove(struct inode *dp, word off);
void iread(struct inode *ip);
word readtarget(struct inode *ip, char *target);
word readi(struct inode *ip, word user, word dst, word off, word n);
word writei(struct inode *ip, word user, word src, word off, word n);
struct inode *dirlookup(struct inode *dp, const char *name, word *poff, word *err);
word dirent_at(struct inode *dp, word off, word sure, word *inum, char *name);
#define AT_SYMLINK_NOFOLLOW 256
struct inode *namei(struct inode *from, const char *path, word follow, word *err);
struct inode *nameiparent(struct inode *from, const char *path, word follow, char *name, word *err);

/* cred.c */
#define MAY_EXEC 1                /* go through, for a directory */
#define MAY_WRITE 2
#define MAY_READ 4
#define S_ISUID 2048              /* 04000 */
#define S_ISGID 1024              /* 02000 */
#define S_ISVTX 512               /* 01000 */
word allowed(struct inode *ip, word want);
word allowed_to(struct inode *ip, word uid, word gid, word want);
word owns(struct inode *ip);
word may_change(struct inode *dp, struct inode *ip);
word may_signal(struct proc *p);
void own_new(struct inode *ip, struct inode *dp, word mode);
void written(struct inode *ip);
word change_mode(struct inode *ip, word mode);
word change_owner(struct inode *ip, word uid, word gid);
void cred_fork(struct proc *p, struct proc *np);

/* sysfile.c */
void close_on_exec(struct proc *p);

/* file.c */
#define FD_NONE 0
#define FD_PIPE 1
#define FD_INODE 2
#define FD_DEVICE 3
#define FD_SOCKET 4
struct pipe;
struct file {
    word type, ref, readable, writable, off;
    word append;                  /* O_APPEND: each write goes to the end */
    word nonblock;                /* O_NONBLOCK: a call does not wait */
    struct pipe *pipe;
    struct socket *socket;
    struct inode *ip;
    struct tty *tty;              /* the terminal, or NULL; */
    word master;                  /* and whether it is the other side of it */
};
struct file *argfd(word n, word *pfd);
word fdalloc(struct file *f);
word fdfree(void);
void set_octets(tryte *dst, word v, word n);
word octets_value(const tryte *src, word n);
struct inode *make_socket(const char *name, word *err);
word path_at(word d, word n, char *buf, struct inode **from);
struct file *filealloc(void);
struct file *filedup(struct file *f);
void fileclose(struct file *f);
word file_writing(struct inode *ip);
word fileread(struct file *f, word dst, word n);
word filewrite(struct file *f, word src, word n);

/* pipe.c */
word pipealloc(struct file **f0, struct file **f1);
void pipeclose(struct pipe *pi, word writable);
word piperead(struct pipe *pi, word dst, word n, word nonblock);
word pipewrite(struct pipe *pi, word src, word n, word nonblock, word quiet);
struct rights;
struct pipe *pipenew(void);
void pipeshut(struct pipe *pi, word writable);
struct rights **pipe_rights(struct pipe *pi);
word pipe_start(struct pipe *pi);
word pipe_end(struct pipe *pi);
void pipe_unread(struct pipe *pi, word start);
word pipe_wait(struct pipe *pi, word nonblock);
word pipe_room(struct pipe *pi, word n, word nonblock);
word pipe_readable(struct pipe *pi);
word pipe_writable(struct pipe *pi);
word pipe_over(struct pipe *pi);

/* socket.c */
struct socket;
void socket_close(struct socket *s);
word socket_send(struct socket *s, word src, word n, word nonblock);
word socket_receive(struct socket *s, word dst, word n, word nonblock);
word socket_readable(struct socket *s);
word socket_writable(struct socket *s);
word socket_over(struct socket *s);

#endif
