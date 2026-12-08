; Conformance: DIV and REM in the three rounding modes (spec §5.3).
; expect: exit 0

_start:
        ; The table of spec §5.3: every sign combination in every mode.
        LI      t0, 7
        LI      t1, 2
        DIV     a0, t0, t1
        LI      a1, 3
        CALL    check                   ; 1: 7 DIV 2 = 3
        REM     a0, t0, t1
        LI      a1, 1
        CALL    check                   ; 2: 7 REM 2 = 1
        DIV.N   a0, t0, t1
        LI      a1, 3
        CALL    check                   ; 3: 7 DIV.N 2 = 3
        REM.N   a0, t0, t1
        LI      a1, 1
        CALL    check                   ; 4: 7 REM.N 2 = 1
        DIV.F   a0, t0, t1
        LI      a1, 3
        CALL    check                   ; 5: 7 DIV.F 2 = 3
        REM.F   a0, t0, t1
        LI      a1, 1
        CALL    check                   ; 6: 7 REM.F 2 = 1
        LI      t0, -7
        LI      t1, 2
        DIV     a0, t0, t1
        LI      a1, -3
        CALL    check                   ; 7: -7 DIV 2 = -3
        REM     a0, t0, t1
        LI      a1, -1
        CALL    check                   ; 8: -7 REM 2 = -1
        DIV.N   a0, t0, t1
        LI      a1, -3
        CALL    check                   ; 9: -7 DIV.N 2 = -3
        REM.N   a0, t0, t1
        LI      a1, -1
        CALL    check                   ; 10: -7 REM.N 2 = -1
        DIV.F   a0, t0, t1
        LI      a1, -4
        CALL    check                   ; 11: -7 DIV.F 2 = -4
        REM.F   a0, t0, t1
        LI      a1, 1
        CALL    check                   ; 12: -7 REM.F 2 = 1
        LI      t0, 8
        LI      t1, 3
        DIV     a0, t0, t1
        LI      a1, 2
        CALL    check                   ; 13: 8 DIV 3 = 2
        REM     a0, t0, t1
        LI      a1, 2
        CALL    check                   ; 14: 8 REM 3 = 2
        DIV.N   a0, t0, t1
        LI      a1, 3
        CALL    check                   ; 15: 8 DIV.N 3 = 3
        REM.N   a0, t0, t1
        LI      a1, -1
        CALL    check                   ; 16: 8 REM.N 3 = -1
        DIV.F   a0, t0, t1
        LI      a1, 2
        CALL    check                   ; 17: 8 DIV.F 3 = 2
        REM.F   a0, t0, t1
        LI      a1, 2
        CALL    check                   ; 18: 8 REM.F 3 = 2
        LI      t0, -8
        LI      t1, 3
        DIV     a0, t0, t1
        LI      a1, -2
        CALL    check                   ; 19: -8 DIV 3 = -2
        REM     a0, t0, t1
        LI      a1, -2
        CALL    check                   ; 20: -8 REM 3 = -2
        DIV.N   a0, t0, t1
        LI      a1, -3
        CALL    check                   ; 21: -8 DIV.N 3 = -3
        REM.N   a0, t0, t1
        LI      a1, 1
        CALL    check                   ; 22: -8 REM.N 3 = 1
        DIV.F   a0, t0, t1
        LI      a1, -3
        CALL    check                   ; 23: -8 DIV.F 3 = -3
        REM.F   a0, t0, t1
        LI      a1, 1
        CALL    check                   ; 24: -8 REM.F 3 = 1
        LI      t0, 8
        LI      t1, -3
        DIV     a0, t0, t1
        LI      a1, -2
        CALL    check                   ; 25: 8 DIV -3 = -2
        REM     a0, t0, t1
        LI      a1, 2
        CALL    check                   ; 26: 8 REM -3 = 2
        DIV.N   a0, t0, t1
        LI      a1, -3
        CALL    check                   ; 27: 8 DIV.N -3 = -3
        REM.N   a0, t0, t1
        LI      a1, -1
        CALL    check                   ; 28: 8 REM.N -3 = -1
        DIV.F   a0, t0, t1
        LI      a1, -3
        CALL    check                   ; 29: 8 DIV.F -3 = -3
        REM.F   a0, t0, t1
        LI      a1, -1
        CALL    check                   ; 30: 8 REM.F -3 = -1
        LI      t0, -8
        LI      t1, -3
        DIV     a0, t0, t1
        LI      a1, 2
        CALL    check                   ; 31: -8 DIV -3 = 2
        REM     a0, t0, t1
        LI      a1, -2
        CALL    check                   ; 32: -8 REM -3 = -2
        DIV.N   a0, t0, t1
        LI      a1, 3
        CALL    check                   ; 33: -8 DIV.N -3 = 3
        REM.N   a0, t0, t1
        LI      a1, 1
        CALL    check                   ; 34: -8 REM.N -3 = 1
        DIV.F   a0, t0, t1
        LI      a1, 2
        CALL    check                   ; 35: -8 DIV.F -3 = 2
        REM.F   a0, t0, t1
        LI      a1, -2
        CALL    check                   ; 36: -8 REM.F -3 = -2
        ; Ties round toward zero in nearest mode.
        LI      t0, 3
        LI      t1, 2
        DIV.N   a0, t0, t1
        LI      a1, 1
        CALL    check                   ; 37: 3 DIV.N 2 = 1, a tie
        REM.N   a0, t0, t1
        LI      a1, 1
        CALL    check                   ; 38: 3 REM.N 2 = 1
        LI      t0, -3
        LI      t1, 2
        DIV.N   a0, t0, t1
        LI      a1, -1
        CALL    check                   ; 39: -3 DIV.N 2 = -1, a tie
        REM.N   a0, t0, t1
        LI      a1, -1
        CALL    check                   ; 40: -3 REM.N 2 = -1
        ; Division cannot overflow: the range is symmetric.
        LI      t0, 3812798742493
        LI      t1, -1
        DIV     a0, t0, t1
        LI      a1, -3812798742493
        CALL    check                   ; 41: MAX DIV −1 = MIN
        REM     a0, t0, t1
        LI      a1, 0
        CALL    check                   ; 42: MAX REM −1 = 0
        LI      t0, -3812798742493
        LI      t1, 7
        DIV.F   a0, t0, t1
        LI      a1, -544685534642
        CALL    check                   ; 43: MIN DIV.F 7
        REM.F   a0, t0, t1
        LI      a1, 1
        CALL    check                   ; 44: MIN REM.F 7
        LI      t0, 3812798742493
        LI      t1, 2541865828329
        DIV.N   a0, t0, t1
        LI      a1, 1
        CALL    check                   ; 45: MAX DIV.N 3²⁶, just below a tie
        REM.N   a0, t0, t1
        LI      a1, 1270932914164
        CALL    check                   ; 46: MAX REM.N 3²⁶
        ; A zero dividend gives zero in every mode.
        LI      t1, -5
        DIV.F   a0, zero, t1
        LI      a1, 0
        CALL    check                   ; 47: 0 DIV.F −5 = 0
        REM.F   a0, zero, t1
        LI      a1, 0
        CALL    check                   ; 48: 0 REM.F −5 = 0
        ; rd may be one of the sources.
        LI      t0, 100
        LI      t1, 7
        DIV     t0, t0, t1
        MV      a0, t0
        LI      a1, 14
        CALL    check                   ; 49: 100 DIV 7 into the dividend's register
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
