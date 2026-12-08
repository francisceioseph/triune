; Conformance: LT, LW, ST and SW (spec §3.2, §5.7).
; expect: exit 0

_start:
        LA      t0, trytes
        LT      a0, 0(t0)
        LI      a1, -9841
        CALL    check                   ; 1: the smallest tryte
        LT      a0, 1(t0)
        LI      a1, 9841
        CALL    check                   ; 2: the largest tryte
        LA      t0, words
        LW      a0, 0(t0)
        LI      a1, -3812798742493
        CALL    check                   ; 3: the smallest word
        LW      a0, 3(t0)
        LI      a1, 1234567
        CALL    check                   ; 4: a positive offset
        ADDI    t1, t0, 6
        LW      a0, -3(t1)
        LI      a1, 1234567
        CALL    check                   ; 5: a negative offset
        ; A word is stored as three trytes, least significant first.
        LA      t0, buffer
        LI      t1, 1162222102          ; 1 − 2 × 3⁹ + 3 × 3¹⁸
        SW      t1, 0(t0)
        LT      a0, 0(t0)
        LI      a1, 1
        CALL    check                   ; 6: trits t0–t8
        LT      a0, 1(t0)
        LI      a1, -2
        CALL    check                   ; 7: trits t9–t17
        LT      a0, 2(t0)
        LI      a1, 3
        CALL    check                   ; 8: trits t18–t26
        LW      a0, 0(t0)
        MV      a1, t1
        CALL    check                   ; 9: SW then LW
        ; ST keeps trits t0–t8 of the source: wrap₉ of its value.
        LI      t1, 9842
        ST      t1, 3(t0)
        LT      a0, 3(t0)
        LI      a1, -9841
        CALL    check                   ; 10: wrap₉(9 842) = −9 841
        LI      t1, 3812798742493
        ST      t1, 4(t0)
        LT      a0, 4(t0)
        LI      a1, 9841
        CALL    check                   ; 11: the low nine trits of MAX
        ; ST changes one tryte and leaves its neighbors alone.
        LT      a0, 3(t0)
        LI      a1, -9841
        CALL    check                   ; 12: the tryte below is unchanged
        LT      a0, 5(t0)
        LI      a1, 0
        CALL    check                   ; 13: the tryte above is unchanged
        ; Storing r0 writes zero.
        SW      zero, 0(t0)
        LW      a0, 0(t0)
        LI      a1, 0
        CALL    check                   ; 14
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

trytes: .tryte  -9841, 9841, 0
words:  .word   -3812798742493, 1234567
buffer: .space  9
