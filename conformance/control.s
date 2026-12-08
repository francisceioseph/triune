; Conformance: JAL, JALR, B3, LUI and AUIPC (spec §5.8).
; expect: exit 0
;
; Addresses are compared with the values of labels: the program is
; assembled at 0h1000 (= 19683), so every label fits an imm15.

_start:
        ; JAL links the address of the next instruction and jumps forward.
        JAL     t2, forward
link1:  J       fail                    ; never reached
forward:
        MV      a0, t2
        ADDI    a1, zero, link1
        CALL    check                   ; 1: the link of JAL
        ; JAL backward, with r0 as the link register.
        J       ahead
back:   J       after_back
ahead:  J       back
after_back:
        ; JALR to a register plus an offset; rd may be rs1.
        ADDI    t0, zero, jalr_base
        JALR    t0, t0, 3               ; skips the instruction at jalr_base
jalr_base:
        J       fail
        MV      a0, t0
        ADDI    a1, zero, jalr_base
        CALL    check                   ; 2: the link of JALR, read after rs1
        ; B3 takes one of three targets.
        LI      a2, 5
        LI      a3, 9
        CALL    classify
        LI      a1, -1
        CALL    check                   ; 3: 5 < 9
        LI      a2, 9
        CALL    classify
        LI      a1, 0
        CALL    check                   ; 4: 9 = 9
        LI      a3, 5
        CALL    classify
        LI      a1, 1
        CALL    check                   ; 5: 9 > 5
        LI      a2, 3812798742493
        LI      a3, -3812798742493
        CALL    classify
        LI      a1, 1
        CALL    check                   ; 6: MAX > MIN, compared exactly
        ; An offset of +1 falls through.
        B3      a2, a3, +1, +1, +1
        ; LUI loads imm18 × 3⁹.
        LUI     a0, 1
        LI      a1, 19683
        CALL    check                   ; 7
        LUI     a0, -1
        LI      a1, -19683
        CALL    check                   ; 8
        LUI     a0, 193710244
        LI      a1, 3812798732652
        CALL    check                   ; 9: the largest imm18
        ; AUIPC adds imm18 × 3⁹ to its own address.
here:   AUIPC   a0, 0
        ADDI    a1, zero, here
        CALL    check                   ; 10
there:  AUIPC   a0, -1
        ADDI    a1, zero, there
        ADDI    a1, a1, -19683
        CALL    check                   ; 11
        LI      a0, 0
        LI      a5, 1
        ECALL

; classify(a2, a3) -> a0: sign(a2 − a3) by a three-way branch.
classify:
        B3      a2, a3, less, equal, greater
less:   LI      a0, -1
        RET
equal:  LI      a0, 0
        RET
greater:
        LI      a0, 1
        RET

; check: counts one check in s0 and exits with that count if a0 ≠ a1.
check:  ADDI    s0, s0, 1
        BNE     a0, a1, fail
        RET
fail:   MV      a0, s0
        LI      a5, 1
        ECALL
