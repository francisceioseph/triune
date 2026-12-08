; Conformance: TMIN, TMAX, TMUL, TSUM, TCONS and their immediate forms (spec §5.5).
; expect: exit 0
;
; The low nine trits of 0t111000TTT (= 9464) and 0t10T10T10T (= 6056) pair
; every trit with every trit, so each check covers a whole truth table.

_start:
        LI      t0, 9464                ; 0t111000TTT
        LI      t1, 6056                ; 0t10T10T10T
        TMIN    a0, t0, t1
        LI      a1, 5792                ; 0t10T00TTTT
        CALL    check                   ; 1
        TMAX    a0, t0, t1
        LI      a1, 9728                ; 0t11110010T
        CALL    check                   ; 2
        TMUL    a0, t0, t1
        LI      a1, 5824                ; 0t10T000T01
        CALL    check                   ; 3
        TSUM    a0, t0, t1
        LI      a1, -4160               ; 0tT1010T0T1
        CALL    check                   ; 4
        TCONS   a0, t0, t1
        LI      a1, 6560                ; 0t10000000T
        CALL    check                   ; 5
        ; The immediate forms, with the same operands.
        TMINI   a0, t0, 6056
        LI      a1, 5792
        CALL    check                   ; 6
        TMAXI   a0, t0, 6056
        LI      a1, 9728
        CALL    check                   ; 7
        TMULI   a0, t0, 6056
        LI      a1, 5824
        CALL    check                   ; 8
        TSUMI   a0, t0, 6056
        LI      a1, -4160
        CALL    check                   ; 9
        TCONSI  a0, t0, 6056
        LI      a1, 6560
        CALL    check                   ; 10
        ; The immediate is padded with 0 trits, so trits t15–t26 of the result
        ; are min(·, 0), max(·, 0), 0, unchanged and 0 (spec §5.5).
        LI      t0, 3812798742493       ; every trit 1
        TMINI   a0, t0, 5               ; 5 = 0t1TT
        LI      a1, 5
        CALL    check                   ; 11
        TMAXI   a0, t0, 5
        MV      a1, t0
        CALL    check                   ; 12
        TMULI   a0, t0, 5
        LI      a1, 5
        CALL    check                   ; 13
        TSUMI   a0, t0, 5
        LI      a1, 3812798742471
        CALL    check                   ; 14
        TCONSI  a0, t0, 5
        LI      a1, 9                   ; 0t100
        CALL    check                   ; 15
        ; Multiplying every trit by T is negation (spec §5.5, Note).
        LI      t1, -3812798742493      ; every trit T
        TMUL    a0, t0, t1
        MV      a1, t1
        CALL    check                   ; 16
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
