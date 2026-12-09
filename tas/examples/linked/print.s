; print(a0 = address, a1 = length): writes octets to standard output and
; counts the calls in `calls`, a 32-bit counter in .bss.

        .include "sys.inc"

        .global print, calls
print:
        MV      a2, a1
        MV      a1, a0
        LI      a0, STDOUT
        syscall SYS_WRITE
        LA      t0, calls
        LO32U   t1, 0(t0)
        ADDI    t1, t1, 1
        SO32    t1, 0(t0)
        RET

        .bss
        .align  4
calls:  .space  4
