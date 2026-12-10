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
