; Conformance: LR.W and SC.W (spec §8.11).
; expect: exit 0

_start:
        LA      a2, word
        LA      a3, other
        ; LR.W loads like LW; SC.W after it stores and writes 0.
        LR.W    a0, (a2)
        LI      a1, 1234567
        CALL    check                   ; 1: LR.W reads the word
        LI      t0, 7654321
        SC.W    a0, t0, (a2)
        LI      a1, 0
        CALL    check                   ; 2: SC.W succeeds
        LW      a0, 0(a2)
        LI      a1, 7654321
        CALL    check                   ; 3: and stores
        ; SC.W ends the reservation, so a second one fails and stores nothing.
        LI      t0, 5
        SC.W    a0, t0, (a2)
        LI      a1, 1
        CALL    check                   ; 4: SC.W without a reservation fails
        LW      a0, 0(a2)
        LI      a1, 7654321
        CALL    check                   ; 5: and stores nothing
        ; SC.W to another word than the reserved one fails.
        LR.W    t1, (a2)
        SC.W    a0, t0, (a3)
        LI      a1, 1
        CALL    check                   ; 6: SC.W to another address fails
        LW      a0, 0(a3)
        LI      a1, 0
        CALL    check                   ; 7: that word is unchanged
        ; A store to another word keeps the reservation.
        LR.W    t1, (a2)
        SW      t0, 0(a3)
        SC.W    a0, t0, (a2)
        LI      a1, 0
        CALL    check                   ; 8: a store elsewhere does not end it
        ; A store to any tryte of the reserved word ends the reservation.
        LR.W    t1, (a2)
        ST      t0, 2(a2)
        SC.W    a0, t0, (a2)
        LI      a1, 1
        CALL    check                   ; 9: ST to the last tryte ends it
        LR.W    t1, (a2)
        SW      t0, 0(a2)
        SC.W    a0, t0, (a2)
        LI      a1, 1
        CALL    check                   ; 10: SW to the word ends it
        ; A new LR.W replaces the reservation.
        LR.W    t1, (a3)
        LR.W    t1, (a2)
        SC.W    a0, t0, (a3)
        LI      a1, 1
        CALL    check                   ; 11: only the last LR.W counts
        ; With rd = r0 the result is discarded, but the store happens.
        LI      t0, -9
        LR.W    t1, (a2)
        SC.W    zero, t0, (a2)
        LW      a0, 0(a2)
        LI      a1, -9
        CALL    check                   ; 12: SC.W zero, ... still stores
        ; The atomic increment of §8.11.
        LI      t0, 41
        SW      t0, 0(a2)
retry:  LR.W    t0, (a2)
        ADDI    t0, t0, 1
        SC.W    t1, t0, (a2)
        BNE     t1, zero, retry
        LW      a0, 0(a2)
        LI      a1, 42
        CALL    check                   ; 13: the increment
        ; LR.W may load into its own address register.
        MV      t2, a2
        LR.W    t2, (t2)
        MV      a0, t2
        LI      a1, 42
        CALL    check                   ; 14: rd = rs1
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

word:   .word   1234567
other:  .word   0
