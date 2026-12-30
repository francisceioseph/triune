/* syscall.c: the system call table (os/interface.md). The number is in a5,
   up to five arguments in a0 … a4, and the result goes back in a0: a value,
   or −errno. The numbers are Linux's generic ones (ADR-0028). */
#include "kernel.h"

word sys_getcwd(void);
word sys_dup(void);
word sys_dup3(void);
word sys_fcntl(void);
word sys_fchdir(void);
word sys_faccessat2(void);
word sys_mkdirat(void);
word sys_unlinkat(void);
word sys_chdir(void);
word sys_openat(void);
word sys_close(void);
word sys_pipe2(void);
word sys_getdents64(void);
word sys_lseek(void);
word sys_read(void);
word sys_ppoll(void);
word sys_write(void);
word sys_fstat(void);
word sys_exit(void);
word sys_exit_group(void);
word sys_set_tid_address(void);
word sys_gettid(void);
word sys_tgkill(void);
word sys_yield(void);
word sys_getpriority(void);
word sys_setpriority(void);
word sys_getaffinity(void);
word sys_kill(void);
word sys_sigaltstack(void);
word sys_rt_sigaction(void);
word sys_rt_sigprocmask(void);
word sys_rt_sigsuspend(void);
word sys_rt_sigreturn(void);
word sys_setitimer(void);
word sys_setpgid(void);
word sys_getpgid(void);
word sys_getsid(void);
word sys_setsid(void);
word sys_rt_sigpending(void);
word sys_rt_sigtimedwait(void);
word sys_ioctl(void);
word sys_uname(void);
word sys_getpid(void);
word sys_getrusage(void);
word sys_sysinfo(void);
word sys_getppid(void);
word sys_brk(void);
word sys_mmap(void);
word sys_munmap(void);
word sys_mprotect(void);
word sys_msync(void);
word sys_clone(void);
word sys_execve(void);
word sys_renameat(void);
word sys_linkat(void);
word sys_faccessat(void);
word sys_ftruncate(void);
word sys_clock_gettime(void);
word sys_nanosleep(void);
word sys_utimensat(void);
word sys_wait4(void);
word sys_socket(void);
word sys_socketpair(void);
word sys_bind(void);
word sys_listen(void);
word sys_connect(void);
word sys_getsockname(void);
word sys_getpeername(void);
word sys_setsockopt(void);
word sys_getsockopt(void);
word sys_shutdown(void);
word sys_sendmsg(void);
word sys_recvmsg(void);
word sys_accept4(void);
word sys_pread(void);
word sys_pwrite(void);
word sys_mknodat(void);
word sys_waitid(void);
word sys_clock_settime(void);
word sys_clock_getres(void);
word sys_getresuid(void);
word sys_setresuid(void);
word sys_setresgid(void);
word sys_statfs(void);
word sys_fstatfs(void);
word sys_getresgid(void);

word sys_sync(void);
word sys_symlinkat(void);
word sys_readlinkat(void);
word sys_newfstatat(void);
word sys_fsync(void);
word sys_fchmod(void);
word sys_fchmodat(void);
word sys_fchownat(void);
word sys_fchown(void);
word sys_setregid(void);
word sys_setgid(void);
word sys_getgroups(void);
word sys_setgroups(void);
word sys_vhangup(void);
word sys_setreuid(void);
word sys_setuid(void);
word sys_umask(void);
word sys_getuid(void);
word sys_geteuid(void);
word sys_getgid(void);
word sys_getegid(void);

/* Argument n, in 0 … 4. */
word arg(word n) {
    struct trapframe *tf = &mythread()->tf;
    if (n == 0)
        return tf->a0;
    if (n == 1)
        return tf->a1;
    if (n == 2)
        return tf->a2;
    if (n == 3)
        return tf->a3;
    return tf->a4;
}

/* Copies the string at user address addr. Returns its length, or −errno. */
word fetchstr(word addr, char *buf, word max) {
    word n = copyinstr(myproc()->space, buf, addr, max);
    if (n == -2)
        return -ENAMETOOLONG;
    if (n < 0)
        return -EFAULT;
    return n;
}

/* A call that changes files, as one step of the journal. */
static word changing(word (*call)(void)) {
    if (begin_op() < 0)
        return -EIO;
    word r = call();
    end_op();
    return r;
}

static void do_call(void) {
    struct thread *t = mythread();
    word r;
    word number = t->tf.a5;
    switch (number) {
    case 17: r = sys_getcwd(); break;
    case 23: r = sys_dup(); break;
    case 24: r = sys_dup3(); break;
    case 25: r = sys_fcntl(); break;
    case 29: r = sys_ioctl(); break;
    case 33: r = changing(sys_mknodat); break;
    case 34: r = changing(sys_mkdirat); break;
    case 35: r = changing(sys_unlinkat); break;
    case 36: r = changing(sys_symlinkat); break;
    case 37: r = changing(sys_linkat); break;
    case 38: r = changing(sys_renameat); break;
    case 43: r = sys_statfs(); break;
    case 44: r = sys_fstatfs(); break;
    case 46: r = changing(sys_ftruncate); break;
    case 48: r = sys_faccessat(); break;
    case 49: r = sys_chdir(); break;
    case 50: r = sys_fchdir(); break;
    case 52: r = changing(sys_fchmod); break;
    case 53: r = changing(sys_fchmodat); break;
    case 54: r = changing(sys_fchownat); break;
    case 55: r = changing(sys_fchown); break;
    case 56: r = sys_openat(); break;
    case 57: r = sys_close(); break;
    case 58: r = sys_vhangup(); break;
    case 59: r = sys_pipe2(); break;
    case 61: r = sys_getdents64(); break;
    case 62: r = sys_lseek(); break;
    case 63: r = sys_read(); break;
    case 64: r = sys_write(); break;
    case 67: r = sys_pread(); break;
    case 68: r = sys_pwrite(); break;
    case 73: r = sys_ppoll(); break;
    case 78: r = sys_readlinkat(); break;
    case 79: r = sys_newfstatat(); break;
    case 80: r = sys_fstat(); break;
    case 81: r = sys_sync(); break;
    case 82: r = sys_fsync(); break;
    case 83: r = sys_fsync(); break;
    case 88: r = changing(sys_utimensat); break;
    case 93: r = sys_exit(); break;
    case 94: r = sys_exit_group(); break;
    case 95: r = sys_waitid(); break;
    case 96: r = sys_set_tid_address(); break;
    case 98: r = sys_futex(); break;
    case 101: r = sys_nanosleep(); break;
    case 103: r = sys_setitimer(); break;
    case 112: r = sys_clock_settime(); break;
    case 113: r = sys_clock_gettime(); break;
    case 114: r = sys_clock_getres(); break;
    case 123: r = sys_getaffinity(); break;
    case 124: r = sys_yield(); break;
    case 129: r = sys_kill(); break;
    case 131: r = sys_tgkill(); break;
    case 132: r = sys_sigaltstack(); break;
    case 133: r = sys_rt_sigsuspend(); break;
    case 134: r = sys_rt_sigaction(); break;
    case 135: r = sys_rt_sigprocmask(); break;
    case 139: r = sys_rt_sigreturn(); break;
    case 140: r = sys_setpriority(); break;
    case 141: r = sys_getpriority(); break;
    case 143: r = sys_setregid(); break;
    case 144: r = sys_setgid(); break;
    case 145: r = sys_setreuid(); break;
    case 146: r = sys_setuid(); break;
    case 147: r = sys_setresuid(); break;
    case 148: r = sys_getresuid(); break;
    case 149: r = sys_setresgid(); break;
    case 150: r = sys_getresgid(); break;
    case 154: r = sys_setpgid(); break;
    case 155: r = sys_getpgid(); break;
    case 158: r = sys_getgroups(); break;
    case 159: r = sys_setgroups(); break;
    case 160: r = sys_uname(); break;
    case 165: r = sys_getrusage(); break;
    case 166: r = sys_umask(); break;
    case 172: r = sys_getpid(); break;
    case 173: r = sys_getppid(); break;
    case 174: r = sys_getuid(); break;
    case 175: r = sys_geteuid(); break;
    case 176: r = sys_getgid(); break;
    case 177: r = sys_getegid(); break;
    case 178: r = sys_gettid(); break;
    case 179: r = sys_sysinfo(); break;
    case 198: r = sys_socket(); break;
    case 199: r = sys_socketpair(); break;
    case 200: r = sys_bind(); break;
    case 201: r = sys_listen(); break;
    case 203: r = sys_connect(); break;
    case 204: r = sys_getsockname(); break;
    case 205: r = sys_getpeername(); break;
    case 208: r = sys_setsockopt(); break;
    case 209: r = sys_getsockopt(); break;
    case 210: r = sys_shutdown(); break;
    case 211: r = sys_sendmsg(); break;
    case 212: r = sys_recvmsg(); break;
    case 242: r = sys_accept4(); break;
    case 214: r = sys_brk(); break;
    case 215: r = sys_munmap(); break;
    case 220: r = sys_clone(); break;
    case 221: r = sys_execve(); break;
    case 222: r = sys_mmap(); break;
    case 226: r = sys_mprotect(); break;
    case 227: r = sys_msync(); break;
    case 260: r = sys_wait4(); break;
    case 439: r = sys_faccessat2(); break;
    case 136: r = sys_rt_sigpending(); break;
    case 137: r = sys_rt_sigtimedwait(); break;
    case 156: r = sys_getsid(); break;
    case 157: r = sys_setsid(); break;
    default: r = -ENOSYS; break;
    }
    let_go_files();
    t->resumed = 0;
    /* What rt_sigreturn gives is the program's own. */
    if (number != 139 && (r == -ERESTART || r == -ERESTARTNOHAND)) {
        /* signal_deliver may start it again. */
        t->again = -r;
        r = -EINTR;
    }
    t->tf.a0 = r;
}

void syscall(void) {
    struct proc *p = myproc();
    p->used.calls++;
    if (p->trace != NULL && p->followed)
        trace_call(mythread()->tf.a5, do_call);
    else
        do_call();
}
