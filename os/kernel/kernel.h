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
#define NTHREAD 81                /* threads, of all processes */
#define NHELD 3                   /* files that one call uses */
#define NHART 9                   /* harts (spec §9.6) */
#define NOFILE 81                 /* open files per process */
#define NFILE 243                 /* open files in the system */
/* Inodes in memory: one for each open file, one for the working directory
   of each process, one for each object, and some for the call that runs.
   Calls about files sleep only for the disk, and no other goes on meanwhile
   (ADR-0087). So only one runs, and it holds at most six: the table cannot
   fill (ADR-0077). */
#define NSOCK 64                  /* sockets */
#define SOCKPATH 108              /* octets of a socket's name */
#define NINODE (NFILE + NPROC + NOBJECT + NSOCK + 12)
#define NSPACE (NPROC + 1)        /* address spaces: execve makes one before it frees one */
#define NREGION 81                /* regions of an address space */
#define NOBJECT 81                /* programs with pages in memory, and mappings that
                                     processes share */
#define EXEC_HEADER 168           /* octets of an executable's header (spec §12.6) */
#define SEGMENTS 3                /* of an executable: text, constants and data */
#define LOGSIZE 54                /* blocks of the journal, without its header */
#define OPBLOCKS 27               /* the most that one step of a call changes */
#define OPDATA 12                 /* of which a write fills with data */
#define NBUF 81                   /* blocks in the cache: more than LOGSIZE */
#define REALS 52                  /* words of the 26 registers of real numbers */
#define KSTACK 6552               /* trytes of kernel stack of a hart, a multiple of 24 */
#define ARG_MAX 8192              /* octets of execve's strings, with their 0s, and of
                                     the pointers to them (ADR-0074) */
#define MAXPATH 1024              /* octets in a path, with its 0 */
#define QUANTUM 20000             /* ticks between preemptions */

/* The kernel stacks of threads, below the kernel half (ADR-0114): root entry −1.
   Each has 4 pages of addresses, the first with nothing in it. */
#define KSTACKS (-1163057535)     /* the lowest */
#define KSTACK_PAGES 3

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
#define PTE_STACK 2929            /* V R W A D: a page of a kernel stack */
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
#define ETIMEDOUT 110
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
#define EBUSY 16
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
#define EDEADLK 35
#define ENOLCK 37
#define EOVERFLOW 75
#define ENOTEMPTY 39
#define ENOTSOCK 88
#define EDESTADDRREQ 89
#define EMSGSIZE 90
#define ENOPROTOOPT 92
#define EPROTONOSUPPORT 93
#define ESOCKTNOSUPPORT 94
#define ENOTSUP 95
#define EOPNOTSUPP 95
#define EAFNOSUPPORT 97
#define EADDRINUSE 98
#define EADDRNOTAVAIL 99
#define ENETUNREACH 101
#define ECONNRESET 104
#define ENOBUFS 105
#define EISCONN 106
#define ENOTCONN 107
#define ETOOMANYREFS 109
#define ECONNREFUSED 111
#define EHOSTUNREACH 113
#define EALREADY 114
#define EINPROGRESS 115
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
#define myhart() ((struct hart *)__builtin_thread_pointer())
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
word *kstack_entry(word va);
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
word space_place(struct space *s, word va, void **base, word *at);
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
struct thread;
struct hart {
    word number;
    word stack;                   /* the top of the stack of its scheduler */
    struct thread *thread;        /* what it runs, or NULL, */
    struct thread *gave;          /* the one that just gave its turn up */
    struct context scheduler;
    word mark;                    /* until when its time is given out */
    word idle;                    /* it waits for an interrupt, and no one called it */
    struct thread *reals;         /* whose real numbers its registers hold, or NULL */
};
word hart_count(void);
struct hart *hart_at(word i);
word hartinit(word start);
void hartstart(void);
_Noreturn void hart_main(void);
void kernel_lock(void);
void kernel_unlock(void);
word hart_wake_idle(void);
void hart_wake(struct thread *t);
void hart_poke(struct thread *t);
word hart_elsewhere(struct space *s);
void sfence_all(void);

/* proc.c */
#define UNUSED 0
#define USED 1
#define SLEEPING 2
#define RUNNABLE 3
#define RUNNING 4
#define ZOMBIE 5                  /* a process: it ended, and its parent has not asked */
#define STOPPED 6                 /* a thread, by a signal */
#define ALIVE 7                   /* a process */
struct file;
struct inode;
#define NGROUPS 27                /* as NGROUPS_MAX of <limits.h> */
#define NSIG 32                   /* signals 1 … 31 */
/* The signals sent to a process, or to one thread of it: a set whose digit s − 1
   is signal s, and what siginfo_t says of each. */
struct sent {
    word pending;
    word code[NSIG], from[NSIG], user[NSIG], value[NSIG];
};

/* What runs: a program counter, registers and a stack in the kernel, and what
   POSIX gives to each thread (ADR-0114). */
struct thread {
    word state, tid;
    struct proc *proc;
    void *chan;                   /* asleep: what for, */
    word rests;                   /* and until when at most, or 0 */
    word in_kernel;               /* it stopped in the middle of a call or a fault */
    word kstack_top;              /* the stack is there from the first use on */
    word has_stack;
    struct trapframe tf;
    struct context ctx;
    struct hart *hart;            /* where it runs, or ran last */
    word claim;                   /* the time that it had, more for a nice one */
    word cpu;                     /* the ticks that it ran */
    word reals;                   /* it uses the registers of real numbers, */
    word real[REALS];             /* which are here when they are not in the machine */
    word first;                   /* a0 of the call that runs, to start it again */
    word again;                   /* −1 × what the call returned, if ERESTART… */
    word resumed;                 /* the call that runs was started again, */
    word until;                   /* and waits until this tick */
    struct sent sent;
    word sigblocked;              /* a set of signals */
    word sigsaved, sigsuspended;  /* the blocked set rt_sigsuspend replaced */
    word awaits;                  /* what rt_sigtimedwait waits for */
    word altstack, altsize;       /* where handlers with SA_ONSTACK run; altsize 0 for none */
    struct file *held[NHELD];     /* what the call that runs uses, whoever closes it */
    word clear;                   /* the word to set to 0 at the end, or 0 */
    void *futex;                  /* in futex: the space or the object of the word, */
    word at;                      /* where it is there, */
    word turn;                    /* and who came first */
};

/* What a process did, counted. */
struct usage {
    word minflt, majflt;          /* faults that gave a page, without and with the disk */
    word reads, writes;           /* blocks of the disk that it had to wait for */
    word waits;                   /* how often it slept */
    word turns;                   /* how often another ran while it could have */
    word calls;                   /* system calls */
};

/* What threads share: memory, files, a user, handlers of signals. */
struct proc {
    word state, pid, xstate;
    word threads;                 /* how many it has */
    struct thread *survivor;      /* all others are to end: it runs a program or ends */
    struct proc *parent;
    struct space *space;
    word borrows;                 /* it runs in its parent's memory, which waits */
    struct usage used, cused;     /* its own, and that of the children waited for and theirs */
    struct trace *trace;          /* who watches it, or NULL, */
    word followed, sampled;       /* and whether for its calls, and for where it is */
    word cpu, ccpu;               /* the ticks that it ran, and its children's as above */
    word born;                    /* when it began, in ticks */
    word hart;                    /* where a thread of it ran last */
    word nice;                    /* −20 … 19: how little it wants the processor */
    struct file *ofile[NOFILE];
    struct inode *cwd;
    char name[16];
    word pgid, sid;               /* the process group and the session */
    word ran;                     /* it has run a program since the fork */
    word halted;                  /* a signal stopped it */
    word stopped;                 /* news for wait4: the signal that stopped it, −1 if it
                                     goes on again, or 0 */
    char cloexec[NOFILE];         /* 1 to close a descriptor when a program runs, 2 in the
                                     child of fork, or 3 for both */
    struct sent sent;
    word sighandler[NSIG], sigflags[NSIG], sigrestorer[NSIG], sigmask[NSIG];
    word alarm;                   /* when SIGALRM is due, in ticks, or 0 */
    word uid, euid, suid;         /* the real, effective and saved user */
    word gid, egid, sgid;
    word groups[NGROUPS], ngroups; /* the other groups that it is in */
    word umask;
};
struct proc *myproc(void);
void procinit(void);
struct proc *allocproc(struct thread **first);
void freeproc(struct proc *p);
void userinit(void);
_Noreturn void scheduler(void);
void sched(void);
void yield(void);
void enter_kernel(void);
void leave_kernel(void);
#define CLAIM_QUANTUM (729 * QUANTUM) /* a turn of a process that is not nice */
void sleep(void *chan);
void sleep_until(void *chan, word deadline);
void make_ready(struct thread *t);
word claim_of(struct thread *t);
void thread_hurry(struct thread *t);
word outranked(void);
void wakeup(void *chan);
word kfork(word borrow, word stack);
void give_back(struct proc *p);
_Noreturn void kexit(word status);
word kwait(word pid, word status_addr, word options);
word kwaitid(word type, word id, word info, word options);
word proc_count(void);
word proc_ticks(struct proc *p);
word thread_ticks(struct thread *t);
word proc_table(word dst, word n, word *off);
word kkill(word pid, word sig);
extern word thread_top;
struct thread *thread_at(word i);
#define mythread() (myhart()->thread)
word thread_new(word stack, word tls, word clear);
_Noreturn void thread_end(word status);
void alone(void);
void let_go_files(void);

/* futex.c */
word sys_futex(void);
void futex_wake(word addr, word n);

/* proc.c */
void stacks_reclaim(void);
word stacks_idle(void);
struct proc *proc_at(word i);

/* reals.c */
word reals_begin(struct thread *t, word w);
void reals_leave(struct thread *t);
void reals_forget(struct thread *t);
word reals_enter(struct thread *t);

/* signal.c */
word interrupted(void);
void signal_send(struct proc *p, word s);
void signal_child(struct proc *p, word code, word status);
word put_child(word addr, struct proc *c, word code, word status);
word orphaned(word pgid, word sid);
word group_in(word pgid, word sid);
word signal_refused(word s);
word start_again(word deadline);
word signal_group(word pgid, word s);
void signal_process(word pid, word s);
word signal_killed(void);
word signal_doomed(struct thread *t);
void signal_reset(struct proc *p);
void signal_begin(struct thread *t);
void signal_fork(struct thread *from, struct thread *to);
word signal_thread(word pid, word tid, word s);
void signal_exec(struct proc *p);
word signal_suspend(word addr, word size);
void signal_resume(void);
word signal_waits(struct thread *t);
void signal_deliver(struct thread *t);
void signal_tick(void);
void signal_pipe(void);
word signal_fault(struct thread *t, word s, word address);

/* Major numbers of the devices (os/interface.md §3). */
#define CONSOLE_MAJOR 1
#define SCREEN_MAJOR 2
#define POINTER_MAJOR 3
#define NULL_MAJOR 4
#define TTY_MAJOR 5               /* the terminal of the session */
#define PTMX_MAJOR 6              /* a new pseudo-terminal, from its master */
#define PTS_MAJOR 7               /* the slave whose number is the minor one */
#define PROCESSES_MAJOR 8         /* a line of text for each process (ADR-0092) */
#define NETWORK_MAJOR 9           /* the state of the network, as text (ADR-0117) */
#define TRACE_MAJOR 10            /* what processes do (ADR-0121) */

/* trace.c */
#define TRACE_CALLS 29953         /* 0x7501, as <sys/trace.h> has it */
#define TRACE_SAMPLES 29954
struct trace;
struct trace *trace_open(word *err);
void trace_close(struct trace *tr);
void trace_call(word number, void (*call)(void));
void trace_signal(word s, word from, word handler);
void trace_sample(void);
void trace_fork(struct proc *from, struct proc *p);
void trace_end(word status);
void trace_exec(void);
word trace_ioctl(struct trace *tr, word request, word pid);
word trace_readable(struct trace *tr);
word trace_read(struct trace *tr, word dst, word n, word nonblock);

/* trap.c: the sources of the interrupt controller that the kernel
   enables (spec §9.8): trit n of ENABLE for source n. */
#define SOURCE_CONSOLE 3          /* source 1: 0t10 */
#define SOURCE_DISK 9             /* source 2: 0t100 */
#define SOURCE_POINTER 27         /* source 3: 0t1000 */
#define SOURCE_NETWORK 243        /* source 5: 0t100000 */
void source_enable(word source, word on);
void trapinit(void);
_Noreturn void to_program(void);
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
void pointer_wake_readers(void);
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
void tty_wake_readers(void);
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
extern struct thread *disk_waiter;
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
word timespec_ticks(word addr, word *ticks, word since);

/* fs.c */
#define T_DIR 1
#define T_FILE 2
#define T_DEV 3
#define T_LINK 4                  /* a symbolic link: its data is the target */
#define T_SOCKET 5                /* the name of a socket */
#define T_FIFO 6                  /* the name of a pipe */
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
    struct pipe *fifo;            /* of a T_FIFO that is open, or NULL */
    struct inode *next;           /* in its list of fs.c */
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
word fs_room(word *of);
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
word in_group(struct proc *p, word own, word gid);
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
    word era;                     /* of the console when it was opened, or −1 (file.c) */
    struct pipe *pipe;
    struct socket *socket;
    struct inode *ip;
    struct tty *tty;              /* the terminal, or NULL; */
    word master;                  /* and whether it is the other side of it */
    struct trace *trace;          /* of /dev/trace, or NULL */
};
struct file *argfd(word n, word *pfd);
word fdalloc(struct file *f);
void fdclose(struct proc *p, word fd);
char closing(int flags);
word lock_call(struct file *f, word addr, word get, word wait, word of_file);
void lock_drop(void *owner, struct inode *ip);
word fdfree(void);
void set_octets(tryte *dst, word v, word n);
word octets_value(const tryte *src, word n);
struct inode *make_socket(const char *name, word *err);
word path_at(word d, word n, char *buf, struct inode **from);
struct file *filealloc(void);
extern word console_era;
word taken_away(struct file *f);
struct file *filedup(struct file *f);
void fileclose(struct file *f);
word file_writing(struct inode *ip);
word fileread(struct file *f, word dst, word n);
word fileread_at(struct file *f, word dst, word n, word off);
word filewrite_at(struct file *f, word src, word n, word off);
word filewrite(struct file *f, word src, word n);

/* pipe.c */
word pipealloc(struct file **f0, struct file **f1);
void pipeclose(struct pipe *pi, word writable);
void pipe_open(struct pipe *pi, word readable, word writable);
word pipe_meet(struct pipe *pi, word readable, word writable, word nonblock);
word pipe_leave(struct pipe *pi, word readable, word writable);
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
