; Conformance: ADD, SUB, ADDI, MUL, MULH and the zero register (spec §5.1, §5.3).
; expect: exit 0
;
; Each check computes a value in a0, loads the expected value in a1 and calls
; `check`, which exits with the number of the first check that fails.

_start:
        ; ADD, SUB, ADDI
        LI      t0, 5
        LI      t1, 7
        ADD     a0, t0, t1
        LI      a1, 12
        CALL    check                   ; 1: 5 + 7 = 12
        SUB     a0, t0, t1
        LI      a1, -2
        CALL    check                   ; 2: 5 − 7 = −2
        ADDI    a0, t0, -7174453
        LI      a1, -7174448
        CALL    check                   ; 3: the most negative imm15
        ; wrap27 at the edges of the range
        LI      t0, 3812798742493       ; the largest word
        ADDI    a0, t0, 1
        LI      a1, -3812798742493
        CALL    check                   ; 4: MAX + 1 wraps to MIN
        SUB     a0, zero, t0
        ADDI    a0, a0, -1
        MV      a1, t0
        CALL    check                   ; 5: MIN − 1 wraps to MAX
        ADD     a0, t0, t0
        LI      a1, -1
        CALL    check                   ; 6: MAX + MAX = 3²⁷ − 1, wraps to −1
        ; MUL and MULH
        LI      t1, 2541865828329       ; 3²⁶
        LI      t2, 9
        MUL     a0, t1, t2
        LI      a1, 0
        CALL    check                   ; 7: 3²⁶ × 9: low word 0 (spec §5.3)
        MULH    a0, t1, t2
        LI      a1, 3
        CALL    check                   ; 8: high word 3
        MUL     a0, t0, t0
        LI      a1, 1906399371247
        CALL    check                   ; 9: MAX × MAX, low word
        MULH    a0, t0, t0
        LI      a1, 1906399371246
        CALL    check                   ; 10: MAX × MAX, high word
        LI      t1, 123456789
        LI      t2, -987654321
        MUL     a0, t1, t2
        LI      a1, 672672306861
        CALL    check                   ; 11: low word of a mixed-sign product
        MULH    a0, t1, t2
        LI      a1, -15990
        CALL    check                   ; 12: high word of a mixed-sign product
        ; The zero register reads 0 and ignores writes.
        ADDI    zero, zero, 5
        MV      a0, zero
        LI      a1, 0
        CALL    check                   ; 13: r0 stays 0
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
