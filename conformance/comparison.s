; Conformance: CMP and CMPI (spec §5.4).
; expect: exit 0

_start:
        LI      t0, -42
        LI      t1, 17
        CMP     a0, t0, t1
        LI      a1, -1
        CALL    check                   ; 1: −42 < 17
        CMP     a0, t1, t0
        LI      a1, 1
        CALL    check                   ; 2: 17 > −42
        CMP     a0, t1, t1
        LI      a1, 0
        CALL    check                   ; 3: 17 = 17
        CMPI    a0, t0, -42
        LI      a1, 0
        CALL    check                   ; 4: CMPI equal
        CMPI    a0, t0, -7174453
        LI      a1, 1
        CALL    check                   ; 5: CMPI against the most negative imm15
        CMPI    a0, t1, 7174453
        LI      a1, -1
        CALL    check                   ; 6: CMPI against the largest imm15
        ; The comparison is exact: MAX − MIN does not fit a word, yet MAX > MIN.
        LI      t0, 3812798742493
        LI      t1, -3812798742493
        CMP     a0, t0, t1
        LI      a1, 1
        CALL    check                   ; 7: MAX > MIN
        CMP     a0, t1, t0
        LI      a1, -1
        CALL    check                   ; 8: MIN < MAX
        ; CMP and MUL give the absolute value without a branch (spec §5.4).
        LI      t2, -1234
        CMP     t3, t2, zero
        MUL     a0, t2, t3
        LI      a1, 1234
        CALL    check                   ; 9: |−1234| = 1234
        LI      a0, 0
        LI      a5, 1
        ECALL

; check: counts one check in s0 and exits with that count if a0 ≠ a1.
check:  ADDI    s0, s0, 1
        BNE     a0, a1, fail
        RET
fail:   MV      a0, s0
        LI      a5, 1
        ECALL
