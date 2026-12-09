; Environment calls of the minimal environment (spec §9.4).

        .equ    SYS_EXIT, 1
        .equ    SYS_WRITE, 2
        .equ    STDOUT, 1

; Calls service `number`; the arguments are already in a0 … a4.
.macro syscall number
        LI      a5, \number
        ECALL
.endm
