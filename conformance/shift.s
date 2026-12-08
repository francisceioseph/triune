; Conformance: SH and SHI (spec §5.6).
; expect: exit 0

_start:
        LI      t0, 5
        SHI     a0, t0, 2
        LI      a1, 45
        CALL    check                   ; 1: 5 × 3² = 45
        ; Right shifts round to nearest (foundations §1.9).
        LI      t0, 4
        SHI     a0, t0, -1
        LI      a1, 1
        CALL    check                   ; 2: 4 / 3 = 1.33 → 1
        LI      t0, 2
        SHI     a0, t0, -1
        LI      a1, 1
        CALL    check                   ; 3: 2 / 3 = 0.67 → 1
        LI      t0, -2
        SHI     a0, t0, -1
        LI      a1, -1
        CALL    check                   ; 4: −2 / 3 = −0.67 → −1
        LI      t0, -1000
        SHI     a0, t0, -2
        LI      a1, -111
        CALL    check                   ; 5: −1000 / 9 = −111.1 → −111
        ; Left shifts wrap: the top trit of MAX is lost.
        LI      t0, 3812798742493
        SHI     a0, t0, 1
        LI      a1, 3812798742492
        CALL    check                   ; 6: wrap27(3 × MAX) = MAX − 1
        SHI     a0, t0, -26
        LI      a1, 1
        CALL    check                   ; 7: MAX keeps one trit after 26 right shifts
        LI      t0, 1
        SHI     a0, t0, 26
        LI      a1, 2541865828329
        CALL    check                   ; 8: 1 × 3²⁶
        ; Amounts of 27 or more in either direction give 0.
        SHI     a0, t0, 27
        LI      a1, 0
        CALL    check                   ; 9: 1 shifted left by 27
        LI      t0, 3812798742493
        SHI     a0, t0, -27
        LI      a1, 0
        CALL    check                   ; 10: MAX shifted right by 27
        ; SH takes the amount from a register, sign included.
        LI      t0, 7
        LI      t1, 3
        SH      a0, t0, t1
        LI      a1, 189
        CALL    check                   ; 11: 7 × 27 = 189
        LI      t1, -1
        SH      a0, t0, t1
        LI      a1, 2
        CALL    check                   ; 12: 7 / 3 = 2.33 → 2
        LI      t1, -3812798742493
        SH      a0, t0, t1
        LI      a1, 0
        CALL    check                   ; 13: an amount of MIN gives 0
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
