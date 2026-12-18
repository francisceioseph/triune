; The arithmetic loop of the speed benchmark: multiplication, addition,
; shifts, logic, comparison and a branch, with no loads or stores.

        .include "loop.inc"

main:   LI      s0, 2000000             ; iterations
        LI      s1, 1
        LI      s2, 0
        LI      s3, 1103515
loop:   MUL     t0, s1, s3
        ADDI    s1, t0, 12345
        SHI     t1, s1, -9
        ADD     s2, s2, t1
        TSUM    s2, s2, s1
        CMP     t2, s2, s1
        SUB     s2, s2, t2
        WRAPU   t3, s2, 32
        BXOR    s1, s1, t3
        ADDI    s0, s0, -1
        BNE     s0, zero, loop
        LI      t0, EXIT
        SW      zero, 0(t0)
