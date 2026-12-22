; sys.s: the system call of Triune OS (os/interface.md).
;
; __syscall(n, a, b, c, d, e) puts n in a5 and the arguments in a0 … a4,
; then traps. The kernel returns a value, or −errno, in a0.

        .global __syscall
__syscall:
        MV      t0, a0
        MV      a0, a1
        MV      a1, a2
        MV      a2, a3
        MV      a3, a4
        MV      a4, a5
        MV      a5, t0
        ECALL
        RET

; __mmap(a, b, c, d, e, f): the one call with six arguments, whose sixth goes
; in t0.
        .global __mmap
__mmap:
        MV      t0, a5
        LI      a5, 222
        ECALL
        RET

; __borrow(stack, f, x): starts a process that uses the memory of this one
; and calls f(x) with sp at stack; f must not return. This process waits until
; the other ends or runs a program (ADR-0082). Returns its id, or −errno. The
; new process starts with the registers of this one, but for a0 and sp.
        .global __borrow
__borrow:
        MV      t3, a1
        MV      t4, a2
        MV      a1, a0
        LI      a0, 16657               ; CLONE_VM + CLONE_VFORK + SIGCHLD
        LI      a5, 220
        ECALL
        BNE     a0, zero, borrow_parent
        MV      a0, t4
        JALR    ra, t3, 0
borrow_parent:
        RET

; __restore_rt: where a signal handler returns (ADR-0045). The kernel puts
; its address in ra before the handler runs; it asks the kernel, through
; rt_sigreturn, for the registers the handler interrupted.
        .global __restore_rt
__restore_rt:
        LI      a5, 139
        ECALL

; setjmp keeps in its argument what a function must leave as it found it
; (spec §11.4), and where it returns to; it returns 0. longjmp brings that back,
; so that setjmp returns again, with longjmp's second argument, or 1 if that
; is 0 (C11 §7.13).
        .global setjmp
setjmp:
        SW      ra, 0(a0)
        SW      sp, 3(a0)
        SW      s0, 6(a0)
        SW      s1, 9(a0)
        SW      s2, 12(a0)
        SW      s3, 15(a0)
        SW      s4, 18(a0)
        SW      s5, 21(a0)
        SW      s6, 24(a0)
        SW      s7, 27(a0)
        SW      s8, 30(a0)
        SW      s9, 33(a0)
        FSD     g1, 36(a0)
        FSD     g2, 42(a0)
        FSD     g3, 48(a0)
        FSD     g4, 54(a0)
        FSD     g5, 60(a0)
        FSD     g6, 66(a0)
        FSD     g7, 72(a0)
        FSD     g8, 78(a0)
        FSD     g9, 84(a0)
        FSD     g10, 90(a0)
        FSD     g11, 96(a0)
        FSD     g12, 102(a0)
        FSD     g13, 108(a0)
        LI      a0, 0
        RET

        .global longjmp
longjmp:
        LW      ra, 0(a0)
        LW      sp, 3(a0)
        LW      s0, 6(a0)
        LW      s1, 9(a0)
        LW      s2, 12(a0)
        LW      s3, 15(a0)
        LW      s4, 18(a0)
        LW      s5, 21(a0)
        LW      s6, 24(a0)
        LW      s7, 27(a0)
        LW      s8, 30(a0)
        LW      s9, 33(a0)
        FLD     g1, 36(a0)
        FLD     g2, 42(a0)
        FLD     g3, 48(a0)
        FLD     g4, 54(a0)
        FLD     g5, 60(a0)
        FLD     g6, 66(a0)
        FLD     g7, 72(a0)
        FLD     g8, 78(a0)
        FLD     g9, 84(a0)
        FLD     g10, 90(a0)
        FLD     g11, 96(a0)
        FLD     g12, 102(a0)
        FLD     g13, 108(a0)
        MV      a0, a1
        BNE     a0, zero, longjmp_return
        LI      a0, 1
longjmp_return:
        RET

; <tmath.h>: what one instruction does (spec §13.5).
        .global tsqrt, tsqrtf, tfma, tfmaf
tsqrt:
        FSQRT.D f1, f1
        RET
tsqrtf:
        FSQRT.W f1, f1
        RET
tfma:
        FMA.D   f1, f1, f2, f3
        RET
tfmaf:
        FMA.W   f1, f1, f2, f3
        RET
