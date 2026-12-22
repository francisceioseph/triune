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
#define NOFILE 16                 /* open files per process */
#define NFILE 64                  /* open files in the system */
/* Inodes in memory: one for each open file, one for the working directory
   and one for the program of each process, and some for the call that runs.
   Calls about files never sleep, so only one runs, and it holds at most six:
   the table cannot fill (ADR-0077). */
#define NINODE (NFILE + 2 * NPROC + 12)
#define NSPACE (NPROC + 1)        /* address spaces: execve makes one before it frees one */
#define NREGION 24                /* regions of an address space */
#define NOBJECT 48                /* executables with pages in memory */
#define EXEC_HEADER 48            /* octets of an executable's header (spec §12.6) */
#define NBUF 32                   /* blocks in the cache */
#define KSTACK 6552               /* trytes of kernel stack per process, a multiple of 24 */
#define ARG_MAX 8192              /* octets of execve's strings, with their 0s, and of
                                     the pointers to them (ADR-0074) */
#define MAXPATH 128               /* octets in a path, with its 0 */
#define QUANTUM 20000             /* ticks between preemptions */

/* The user half of an address space (ADR-0028). */
#define USER_BASE 0h3000000       /* 1 162 261 467: where programs are linked */
#define STACK_TOP 0h4000000       /* 1 549 681 956: the top of the user stack */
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
#define SATP_MODE 0h900000000     /* t26 = 1: 3^26 = 2541865828329 */

/* Linux error values (ADR-0028). */
#define EPERM 1
#define ENOENT 2
#define ESRCH 3
#define EINTR 4
#define EIO 5
#define E2BIG 7
#define ENOEXEC 8
#define EBADF 9
#define ECHILD 10
#define EAGAIN 11
#define ENOMEM 12
#define EFAULT 14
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
#define ENOSYS 38
#define ENOTEMPTY 39

/* start.s: registers, firmware calls and the context switch. */
struct context {
    word ra, sp, s0, s1, s2, s3, s4, s5, s6, s7, s8, s9;
};
struct trapframe {
    word kernel_sp, epc;
    word ra, sp, gp, tp, a0, a1, a2, a3, a4, a5, t0, t1, t2;
    word s0, s1, s2, s3, s4, s5, s6, s7, s8, s9, t3, t4, t5;
};
void swtch(struct context *old, struct context *new);
void userret(struct trapframe *tf);
void uservec(void);
void kernelvec(void);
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
    word flags;                   /* PTE_TEXT or PTE_DATA */
    struct object *object;        /* what it is read from, or NULL for zeros */
    word first;                   /* the object's page at start */
};
struct space {
    word ref;                     /* the processes that use it */
    word root;                    /* the root page table's address */
    word brk;                     /* the end of the heap */
    word heap_base;               /* where the heap began: the data segment's end */
    word heap;                    /* the region the heap is in */
    word stack;                   /* the region of the stack, which grows down */
    word regions;
    struct region region[NREGION];
};
#define ACCESS_READ 0
#define ACCESS_WRITE 1
#define ACCESS_FETCH 2
struct space *space_new(void);
struct space *space_fork(struct space *s);
void space_put(struct space *s);
word space_add(struct space *s, word start, word end, word flags, struct object *object, word first);
word space_fault(struct space *s, word va, word access);
word space_page(struct space *s, word va, word access);
word space_brk(struct space *s, word want);

/* object.c */
struct object *object_of(struct inode *ip, word text, word data);
word object_hold(struct object *o);
void object_put(struct object *o);
word object_page(struct object *o, word k, word *err);
word object_reclaim(void);
word object_idle(void);
word object_busy(word inum);
void object_forget(word inum);

/* proc.c */
#define UNUSED 0
#define USED 1
#define SLEEPING 2
#define RUNNABLE 3
#define RUNNING 4
#define ZOMBIE 5
struct file;
struct inode;
#define NSIG 32                   /* signals 1 … 31 */
struct proc {
    word state, pid, xstate, chan_set;
    void *chan;
    struct proc *parent;
    struct space *space;
    word minflt, majflt;          /* faults that gave a page, without and with the disk */
    word cminflt, cmajflt;        /* those of the children waited for, and theirs */
    word kstack_top;
    struct trapframe tf;
    struct context ctx;
    struct file *ofile[NOFILE];
    struct inode *cwd;
    char name[16];
    word pgid;                    /* the process group */
    word sigpending, sigblocked;  /* sets of signals: digit s − 1 is signal s */
    word sigsaved, sigsuspended;  /* the blocked set rt_sigsuspend replaced */
    word altstack, altsize;       /* where handlers with SA_ONSTACK run; altsize 0 for none */
    word sighandler[NSIG], sigflags[NSIG], sigrestorer[NSIG], sigmask[NSIG];
    word alarm;                   /* when SIGALRM is due, in ticks, or 0 */
};
struct proc *myproc(void);
void procinit(void);
struct proc *allocproc(void);
void freeproc(struct proc *p);
void userinit(void);
_Noreturn void scheduler(void);
void sched(void);
void yield(void);
void sleep(void *chan);
void wakeup(void *chan);
word kfork(void);
_Noreturn void kexit(word status);
word kwait(word pid, word status_addr, word options);
word proc_count(void);
word kkill(word pid, word sig);
struct proc *proc_at(word i);

word consoleioctl(word request, word arg);

/* signal.c */
word interrupted(struct proc *p);
void signal_send(struct proc *p, word s);
word signal_group(word pgid, word s);
void signal_reset(struct proc *p);
void signal_fork(struct proc *from, struct proc *to);
void signal_exec(struct proc *p);
void signal_deliver(struct proc *p);
void signal_tick(void);
void signal_pipe(void);
word signal_fault(struct proc *p, word s);
void signal_keyboard(word pgid, word quit);

/* Major numbers of the devices (os/interface.md §3). */
#define CONSOLE_MAJOR 1
#define SCREEN_MAJOR 2
#define POINTER_MAJOR 3
#define NULL_MAJOR 4

/* trap.c: the sources of the interrupt controller that the kernel
   enables (spec §9.8): trit n of ENABLE for source n. */
#define SOURCE_CONSOLE 3          /* source 1: 0t10 */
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
word pointerread(word dst, word n);
/* poll.c */
void pollwake(void);
/* console.c */
void consoleinit(void);
word console_readable(void);
void consoleintr(void);
void consoletick(void);
word consoleread(word dst, word n);
word consolewrite(word src, word n);

/* disk.c */
word disk_rw(word block, word pa, word write);
word disk_blocks(void);

/* bio.c */
struct buf {
    word valid, refcnt, blockno;
    word data;                    /* the address of the buffer's page */
    struct buf *prev, *next;
};
void binit(void);
struct buf *bread(word blockno);
word bwrite(struct buf *b);
void brelse(struct buf *b);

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
#define DIRSIZ 24
#define NDIRECT 12
#define ROOTINO 1                 /* the root directory's inode */
#define NINDIRECT 729
struct inode {
    word inum, ref, valid;
    word type, major, minor, nlink, size;
    word addrs[NDIRECT + 1];
    word mtime;                   /* seconds since 1970 of the last change */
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
word dirset(struct inode *dp, word off, const char *name, word inum);
word readi(struct inode *ip, word user, word dst, word off, word n);
word writei(struct inode *ip, word user, word src, word off, word n);
struct inode *dirlookup(struct inode *dp, const char *name, word *poff, word *err);
word dirlink(struct inode *dp, const char *name, word inum);
word dirent_at(struct inode *dp, word off, word *inum, char *name);
struct inode *namei(const char *path, word *err);
struct inode *nameiparent(const char *path, char *name, word *err);

/* file.c */
#define FD_NONE 0
#define FD_PIPE 1
#define FD_INODE 2
#define FD_DEVICE 3
struct pipe;
struct file {
    word type, ref, readable, writable, off;
    word append;                  /* O_APPEND: each write goes to the end */
    struct pipe *pipe;
    struct inode *ip;
};
struct file *filealloc(void);
struct file *filedup(struct file *f);
void fileclose(struct file *f);
word file_writing(struct inode *ip);
word fileread(struct file *f, word dst, word n);
word filewrite(struct file *f, word src, word n);

/* pipe.c */
word pipealloc(struct file **f0, struct file **f1);
void pipeclose(struct pipe *pi, word writable);
word piperead(struct pipe *pi, word dst, word n);
word pipewrite(struct pipe *pi, word src, word n);
word pipe_readable(struct pipe *pi);

#endif
