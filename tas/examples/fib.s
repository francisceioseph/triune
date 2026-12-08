; Prints the Fibonacci numbers F(0) to F(20), one per line, computing each
; one with the naive recursive definition: F(n) = F(n - 1) + F(n - 2).
;
;   cargo run -p tas -- tas/examples/fib.s -o fib.tim
;   cargo run -p tvm -- fib.tim

_start:
        LI      s0, 0           ; n
next:   MV      a0, s0
        CALL    fib
        CALL    print_number
        ADDI    s0, s0, 1
        LI      t0, 21
        BLT     s0, t0, next    ; while n < 21
        LI      a5, 1           ; service: exit
        LI      a0, 0           ; status 0
        ECALL

; fib(a0) -> a0. Saves ra, s0 and s1 in a 9-tryte stack frame.
fib:    LI      t0, 2
        BLT     a0, t0, small   ; F(0) = 0 and F(1) = 1
        ADDI    sp, sp, -9
        SW      ra, 0(sp)
        SW      s0, 3(sp)
        SW      s1, 6(sp)
        MV      s0, a0          ; s0 <- n
        ADDI    a0, s0, -1
        CALL    fib
        MV      s1, a0          ; s1 <- F(n - 1)
        ADDI    a0, s0, -2
        CALL    fib
        ADD     a0, a0, s1      ; F(n - 2) + F(n - 1)
        LW      ra, 0(sp)
        LW      s0, 3(sp)
        LW      s1, 6(sp)
        ADDI    sp, sp, 9
small:  RET

; print_number(a0): writes a0 (at least 0) in decimal, then a newline.
; Digits are produced from the last one, so the buffer is filled backward.
print_number:
        LA      t1, buffer_end
        LI      t2, 10          ; the base, and also the octet of "\n"
        ADDI    t1, t1, -1
        SO8     t2, 0(t1)       ; the newline
digit:  REM     t0, a0, t2      ; the last digit
        ADDI    t0, t0, 48      ; as the octet of "0" to "9"
        ADDI    t1, t1, -1
        SO8     t0, 0(t1)
        DIV     a0, a0, t2
        BGT     a0, zero, digit
        LA      a2, buffer_end
        SUB     a2, a2, t1      ; count
        MV      a1, t1          ; address
        LI      a0, 1           ; descriptor: standard output
        LI      a5, 2           ; service: write
        ECALL
        RET

buffer:     .space  16
buffer_end:
