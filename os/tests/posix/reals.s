; Helpers of reals.c: all 26 registers of real numbers at once.

; fill(n): register i gets n + i, for i = 1 … 26.
        .global fill
fill:
        ADDI    a0, a0, 1
        WTOF.D  f1, a0
        ADDI    a0, a0, 1
        WTOF.D  f2, a0
        ADDI    a0, a0, 1
        WTOF.D  f3, a0
        ADDI    a0, a0, 1
        WTOF.D  f4, a0
        ADDI    a0, a0, 1
        WTOF.D  f5, a0
        ADDI    a0, a0, 1
        WTOF.D  f6, a0
        ADDI    a0, a0, 1
        WTOF.D  f7, a0
        ADDI    a0, a0, 1
        WTOF.D  f8, a0
        ADDI    a0, a0, 1
        WTOF.D  f9, a0
        ADDI    a0, a0, 1
        WTOF.D  f10, a0
        ADDI    a0, a0, 1
        WTOF.D  f11, a0
        ADDI    a0, a0, 1
        WTOF.D  f12, a0
        ADDI    a0, a0, 1
        WTOF.D  f13, a0
        ADDI    a0, a0, 1
        WTOF.D  g1, a0
        ADDI    a0, a0, 1
        WTOF.D  g2, a0
        ADDI    a0, a0, 1
        WTOF.D  g3, a0
        ADDI    a0, a0, 1
        WTOF.D  g4, a0
        ADDI    a0, a0, 1
        WTOF.D  g5, a0
        ADDI    a0, a0, 1
        WTOF.D  g6, a0
        ADDI    a0, a0, 1
        WTOF.D  g7, a0
        ADDI    a0, a0, 1
        WTOF.D  g8, a0
        ADDI    a0, a0, 1
        WTOF.D  g9, a0
        ADDI    a0, a0, 1
        WTOF.D  g10, a0
        ADDI    a0, a0, 1
        WTOF.D  g11, a0
        ADDI    a0, a0, 1
        WTOF.D  g12, a0
        ADDI    a0, a0, 1
        WTOF.D  g13, a0
        RET

; wrong(n, step): how many registers do not hold n + step × i.
        .global wrong
wrong:
        MV      t0, a0
        LI      a0, 0
        ADD     t0, t0, a1
        FTOW    t1, f1
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, f2
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, f3
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, f4
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, f5
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, f6
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, f7
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, f8
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, f9
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, f10
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, f11
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, f12
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, f13
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, g1
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, g2
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, g3
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, g4
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, g5
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, g6
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, g7
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, g8
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, g9
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, g10
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, g11
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, g12
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADD     t0, t0, a1
        FTOW    t1, g13
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        RET

; hold(n, f, turns): fills the registers, calls f(turns), and returns wrong(n, 1).
        .global hold
hold:
        ADDI    sp, sp, -24
        SW      ra, 0(sp)
        SW      s0, 3(sp)
        SW      s1, 6(sp)
        SW      s2, 9(sp)
        MV      s0, a0
        MV      s1, a1
        MV      s2, a2
        CALL    fill
        MV      a0, s2
        JALR    ra, s1, 0
        MV      a0, s0
        LI      a1, 1
        CALL    wrong
        LW      ra, 0(sp)
        LW      s0, 3(sp)
        LW      s1, 6(sp)
        LW      s2, 9(sp)
        ADDI    sp, sp, 24
        RET

; fill_g(n), wrong_g(n): those that a function must leave as it found them.
        .global fill_g, wrong_g
fill_g:
        ADDI    a0, a0, 1
        WTOF.D  g1, a0
        ADDI    a0, a0, 1
        WTOF.D  g2, a0
        ADDI    a0, a0, 1
        WTOF.D  g3, a0
        ADDI    a0, a0, 1
        WTOF.D  g4, a0
        ADDI    a0, a0, 1
        WTOF.D  g5, a0
        ADDI    a0, a0, 1
        WTOF.D  g6, a0
        ADDI    a0, a0, 1
        WTOF.D  g7, a0
        ADDI    a0, a0, 1
        WTOF.D  g8, a0
        ADDI    a0, a0, 1
        WTOF.D  g9, a0
        ADDI    a0, a0, 1
        WTOF.D  g10, a0
        ADDI    a0, a0, 1
        WTOF.D  g11, a0
        ADDI    a0, a0, 1
        WTOF.D  g12, a0
        ADDI    a0, a0, 1
        WTOF.D  g13, a0
        RET
wrong_g:
        MV      t0, a0
        LI      a0, 0
        ADDI    t0, t0, 1
        FTOW    t1, g1
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADDI    t0, t0, 1
        FTOW    t1, g2
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADDI    t0, t0, 1
        FTOW    t1, g3
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADDI    t0, t0, 1
        FTOW    t1, g4
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADDI    t0, t0, 1
        FTOW    t1, g5
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADDI    t0, t0, 1
        FTOW    t1, g6
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADDI    t0, t0, 1
        FTOW    t1, g7
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADDI    t0, t0, 1
        FTOW    t1, g8
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADDI    t0, t0, 1
        FTOW    t1, g9
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADDI    t0, t0, 1
        FTOW    t1, g10
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADDI    t0, t0, 1
        FTOW    t1, g11
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADDI    t0, t0, 1
        FTOW    t1, g12
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        ADDI    t0, t0, 1
        FTOW    t1, g13
        SUB     t1, t1, t0
        CMP     t1, t1, zero
        MUL     t1, t1, t1
        ADD     a0, a0, t1
        RET

; malformed(): FADD with a trit that no instruction uses, so that it is illegal
; with the registers on too.
        .global malformed
malformed:
        .word   129140434               ; 3 to the 17th, and FADD.D f0, f0, f0
        RET
