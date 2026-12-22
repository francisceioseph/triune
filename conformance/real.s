; Conformance: extension "F", real numbers in balanced ternary (spec chapter 13).
; expect: exit 0
;
; The expected values were computed with exact fractions, by the functions of
; scripts/ternary_float.py, and are here as words: the low one and the high one.

_start:
        ; FS is 0 after a reset: the registers are off. T turns them on.
        LI      t0, -59049
        CSRW    mstatus, t0
        LA      s1, result
        LA      s2, expected
        LA      s3, numbers
        FCMP    a0, f1, f0
        LI      a1, 0
        CALL    check                   ; 1: every register is 0
        CSRR    a0, mstatus
        LI      a1, -59049
        CALL    check                   ; 2: reading one leaves FS at T
        FLD     f0, 0(s3)
        FCMP    a0, f0, f1
        LI      a1, 0
        CALL    check                   ; 3: f0 stays 0
        ; Arithmetic. Each result is compared as its two words.
        FLD     f1, 0(s3)             ; 0.1
        FLD     g2, 6(s3)             ; 0.2
        FADD.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 0(s2)
        CALL    check                   ; 4
        LW      a0, 3(s1)
        LW      a1, 3(s2)
        CALL    check                   ; 5
        FLD     f1, 0(s3)             ; 0.1
        FLD     g2, 6(s3)             ; 0.2
        FADD.W  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 6(s2)
        CALL    check                   ; 6: cut to an F27
        LW      a0, 3(s1)
        LW      a1, 9(s2)
        CALL    check                   ; 7
        FLD     f1, 12(s3)             ; 1
        FLD     g2, 18(s3)             ; 0t1p-46
        FADD.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 12(s2)
        CALL    check                   ; 8: too small to matter
        LW      a0, 3(s1)
        LW      a1, 15(s2)
        CALL    check                   ; 9
        FLD     f1, 12(s3)             ; 1
        FLD     g2, 24(s3)             ; 0t1p-22
        FADD.W  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 18(s2)
        CALL    check                   ; 10
        LW      a0, 3(s1)
        LW      a1, 21(s2)
        CALL    check                   ; 11
        FLD     f1, 30(s3)             ; 0.3
        FLD     g2, 0(s3)             ; 0.1
        FSUB.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 24(s2)
        CALL    check                   ; 12
        LW      a0, 3(s1)
        LW      a1, 27(s2)
        CALL    check                   ; 13
        FLD     f1, 12(s3)             ; 1
        FLD     g2, 12(s3)             ; 1
        FSUB.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 30(s2)
        CALL    check                   ; 14: the one zero
        LW      a0, 3(s1)
        LW      a1, 33(s2)
        CALL    check                   ; 15
        FLD     f1, 36(s3)             ; inf
        FLD     g2, 36(s3)             ; inf
        FSUB.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 36(s2)
        CALL    check                   ; 16: no number
        LW      a0, 3(s1)
        LW      a1, 39(s2)
        CALL    check                   ; 17
        FLD     f1, 12(s3)             ; 1
        FLD     g2, 42(s3)             ; nan
        FADD.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 42(s2)
        CALL    check                   ; 18: a NaN stays
        LW      a0, 3(s1)
        LW      a1, 45(s2)
        CALL    check                   ; 19
        FLD     f1, 0(s3)             ; 0.1
        FLD     g2, 48(s3)             ; -7.5
        FMUL.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 48(s2)
        CALL    check                   ; 20
        LW      a0, 3(s1)
        LW      a1, 51(s2)
        CALL    check                   ; 21
        FLD     f1, 0(s3)             ; 0.1
        FLD     g2, 54(s3)             ; 10
        FMUL.W  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 54(s2)
        CALL    check                   ; 22
        LW      a0, 3(s1)
        LW      a1, 57(s2)
        CALL    check                   ; 23
        FLD     f1, 60(s3)             ; 1e2300
        FLD     g2, 66(s3)             ; 1e80
        FMUL.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 60(s2)
        CALL    check                   ; 24: too large: ∞
        LW      a0, 3(s1)
        LW      a1, 63(s2)
        CALL    check                   ; 25
        FLD     f1, 66(s3)             ; 1e80
        FLD     g2, 66(s3)             ; 1e80
        FMUL.W  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 66(s2)
        CALL    check                   ; 26: too large for an F27
        LW      a0, 3(s1)
        LW      a1, 69(s2)
        CALL    check                   ; 27
        FLD     f1, 72(s3)             ; 0
        FLD     g2, 36(s3)             ; inf
        FMUL.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 72(s2)
        CALL    check                   ; 28: no number
        LW      a0, 3(s1)
        LW      a1, 75(s2)
        CALL    check                   ; 29
        FLD     f1, 78(s3)             ; 1e-2340
        FLD     g2, 84(s3)             ; 1e-20
        FMUL.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 78(s2)
        CALL    check                   ; 30: a trit or two, next to 0
        LW      a0, 3(s1)
        LW      a1, 81(s2)
        CALL    check                   ; 31
        FLD     f1, 12(s3)             ; 1
        FLD     g2, 90(s3)             ; 2
        FDIV.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 84(s2)
        CALL    check                   ; 32: halfway: toward 0
        LW      a0, 3(s1)
        LW      a1, 87(s2)
        CALL    check                   ; 33
        FLD     f1, 96(s3)             ; -1
        FLD     g2, 90(s3)             ; 2
        FDIV.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 90(s2)
        CALL    check                   ; 34: and from below
        LW      a0, 3(s1)
        LW      a1, 93(s2)
        CALL    check                   ; 35
        FLD     f1, 12(s3)             ; 1
        FLD     g2, 102(s3)             ; 3
        FDIV.W  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 96(s2)
        CALL    check                   ; 36: exact
        LW      a0, 3(s1)
        LW      a1, 99(s2)
        CALL    check                   ; 37
        FLD     f1, 90(s3)             ; 2
        FLD     g2, 54(s3)             ; 10
        FDIV.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 102(s2)
        CALL    check                   ; 38
        LW      a0, 3(s1)
        LW      a1, 105(s2)
        CALL    check                   ; 39
        FLD     f1, 12(s3)             ; 1
        FLD     g2, 72(s3)             ; 0
        FDIV.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 108(s2)
        CALL    check                   ; 40: ∞
        LW      a0, 3(s1)
        LW      a1, 111(s2)
        CALL    check                   ; 41
        FLD     f1, 96(s3)             ; -1
        FLD     g2, 72(s3)             ; 0
        FDIV.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 114(s2)
        CALL    check                   ; 42: its sign is that of the number
        LW      a0, 3(s1)
        LW      a1, 117(s2)
        CALL    check                   ; 43
        FLD     f1, 72(s3)             ; 0
        FLD     g2, 72(s3)             ; 0
        FDIV.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 120(s2)
        CALL    check                   ; 44: no number
        LW      a0, 3(s1)
        LW      a1, 123(s2)
        CALL    check                   ; 45
        FLD     f1, 102(s3)             ; 3
        FLD     g2, 108(s3)             ; -inf
        FDIV.D  g13, f1, g2
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 126(s2)
        CALL    check                   ; 46: 0
        LW      a0, 3(s1)
        LW      a1, 129(s2)
        CALL    check                   ; 47
        FLD     f1, 0(s3)             ; 0.1
        FLD     g2, 54(s3)             ; 10
        FLD     f13, 96(s3)             ; -1
        FMA.D   g13, f1, g2, f13
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 132(s2)
        CALL    check                   ; 48: what a product loses
        LW      a0, 3(s1)
        LW      a1, 135(s2)
        CALL    check                   ; 49
        FLD     f1, 6(s3)             ; 0.2
        FLD     g2, 30(s3)             ; 0.3
        FLD     f13, 12(s3)             ; 1
        FMA.W   g13, f1, g2, f13
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 138(s2)
        CALL    check                   ; 50
        LW      a0, 3(s1)
        LW      a1, 141(s2)
        CALL    check                   ; 51
        FLD     f1, 90(s3)             ; 2
        FSQRT.D g13, f1
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 144(s2)
        CALL    check                   ; 52
        LW      a0, 3(s1)
        LW      a1, 147(s2)
        CALL    check                   ; 53
        FLD     f1, 102(s3)             ; 3
        FSQRT.W g13, f1
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 150(s2)
        CALL    check                   ; 54
        LW      a0, 3(s1)
        LW      a1, 153(s2)
        CALL    check                   ; 55
        FLD     f1, 96(s3)             ; -1
        FSQRT.D g13, f1
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 156(s2)
        CALL    check                   ; 56: no number
        LW      a0, 3(s1)
        LW      a1, 159(s2)
        CALL    check                   ; 57
        FLD     f1, 36(s3)             ; inf
        FSQRT.D g13, f1
        FSD     g13, 0(s1)
        LW      a0, 0(s1)
        LW      a1, 162(s2)
        CALL    check                   ; 58
        LW      a0, 3(s1)
        LW      a1, 165(s2)
        CALL    check                   ; 59
        ; FS is 1 now: a register was written.
        CSRR    a0, mstatus
        LI      a1, 59049
        CALL    check                   ; 60
        ; Comparison: −1, 0, 1, and 2 with a NaN.
        FLD     f1, 0(s3)             ; 0.1
        FLD     g2, 6(s3)             ; 0.2
        FCMP    a0, f1, g2
        LI      a1, -1
        CALL    check                   ; 61
        FLD     f1, 6(s3)             ; 0.2
        FLD     g2, 0(s3)             ; 0.1
        FCMP    a0, f1, g2
        LI      a1, 1
        CALL    check                   ; 62
        FLD     f1, 0(s3)             ; 0.1
        FLD     g2, 0(s3)             ; 0.1
        FCMP    a0, f1, g2
        LI      a1, 0
        CALL    check                   ; 63
        FLD     f1, 108(s3)             ; -inf
        FLD     g2, 48(s3)             ; -7.5
        FCMP    a0, f1, g2
        LI      a1, -1
        CALL    check                   ; 64
        FLD     f1, 36(s3)             ; inf
        FLD     g2, 60(s3)             ; 1e2300
        FCMP    a0, f1, g2
        LI      a1, 1
        CALL    check                   ; 65
        FLD     f1, 36(s3)             ; inf
        FLD     g2, 36(s3)             ; inf
        FCMP    a0, f1, g2
        LI      a1, 0
        CALL    check                   ; 66
        FLD     f1, 42(s3)             ; nan
        FLD     g2, 72(s3)             ; 0
        FCMP    a0, f1, g2
        LI      a1, 2
        CALL    check                   ; 67
        FLD     f1, 42(s3)             ; nan
        FLD     g2, 42(s3)             ; nan
        FCMP    a0, f1, g2
        LI      a1, 2
        CALL    check                   ; 68
        FLD     f1, 72(s3)             ; 0
        FLD     g2, 42(s3)             ; nan
        FCMP    a0, f1, g2
        LI      a1, 2
        CALL    check                   ; 69
        ; To integers: toward 0, to nearest with ties toward 0, and down.
        FLD     f1, 48(s3)             ; -7.5
        FTOW    a0, f1
        LI      a1, -7
        CALL    check                   ; 70
        FTOW.N  a0, f1
        LI      a1, -7
        CALL    check                   ; 71
        FTOW.F  a0, f1
        LI      a1, -8
        CALL    check                   ; 72
        FLD     f1, 30(s3)             ; 0.3
        FTOW    a0, f1
        LI      a1, 0
        CALL    check                   ; 73
        FTOW.N  a0, f1
        LI      a1, 0
        CALL    check                   ; 74
        FTOW.F  a0, f1
        LI      a1, 0
        CALL    check                   ; 75
        FLD     f1, 66(s3)             ; 1e80
        FTOW    a0, f1
        LI      a1, 3812798742493
        CALL    check                   ; 76
        FTOW.N  a0, f1
        LI      a1, 3812798742493
        CALL    check                   ; 77
        FTOW.F  a0, f1
        LI      a1, 3812798742493
        CALL    check                   ; 78
        FLD     f1, 108(s3)             ; -inf
        FTOW    a0, f1
        LI      a1, -3812798742493
        CALL    check                   ; 79
        FTOW.N  a0, f1
        LI      a1, -3812798742493
        CALL    check                   ; 80
        FTOW.F  a0, f1
        LI      a1, -3812798742493
        CALL    check                   ; 81
        FLD     f1, 42(s3)             ; nan
        FTOW    a0, f1
        LI      a1, 3812798742493
        CALL    check                   ; 82
        FTOW.N  a0, f1
        LI      a1, 3812798742493
        CALL    check                   ; 83
        FTOW.F  a0, f1
        LI      a1, 3812798742493
        CALL    check                   ; 84
        ; From integers. The largest word is exact in an F54, and not in an F27.
        LI      s4, 3812798742493
        WTOF.D  f1, s4
        FTOW    a0, f1
        MV      a1, s4
        CALL    check                   ; 85
        LI      t0, 3812798742488
        WTOF.W  f1, t0
        FTOW    a0, f1
        LI      a1, 3812798742372
        CALL    check                   ; 86
        LI      t0, 1234567890123
        WTOF.W  f1, t0
        FTOW    a0, f1
        LI      a1, 1234567890090
        CALL    check                   ; 87
        ; An F27 in memory: a store cuts, and a load widens.
        FLD     f1, 0(s3)                ; 0.1
        FSW     f1, 0(s1)
        LW      a0, 0(s1)
        LI      a1, 1881817541220
        CALL    check                   ; 88
        FLW     g1, 0(s1)
        FCUT    f2, f1
        FCMP    a0, g1, f2
        LI      a1, 0
        CALL    check                   ; 89: FCUT gives the same
        FCMP    a0, g1, f1
        LI      a1, 1
        CALL    check                   ; 90: which is not 0.1 as an F54
        FLD     f1, 42(s3)               ; nan
        FSW     f1, 0(s1)
        LW      a0, 0(s1)
        LI      a1, 3812798742493
        CALL    check                   ; 91: the NaN of an F27
        FLW     f2, 0(s1)
        FSD     f2, 0(s1)
        LW      a0, 3(s1)
        LI      a1, 3812798742493
        CALL    check                   ; 92: and back
        FNEG    f1, f0
        FCMP    a0, f1, f0
        LI      a1, 0
        CALL    check                   ; 93: −0 is 0
        ; The directives give the words of the numbers.
        LA      t0, small
        LW      a0, 0(t0)
        LI      a1, 1881817541220
        CALL    check                   ; 94
        LW      a0, 3(t0)
        LI      a1, -1900297498545
        CALL    check                   ; 95
        LW      a0, 6(t0)
        LI      a1, -3802338389291
        CALL    check                   ; 96
        LI      a0, 0
        LI      a5, 1
        ECALL

; a0 is the computed value, a1 the expected one.
check:  ADDI    s0, s0, 1
        BNE     a0, a1, fail
        RET
fail:   MV      a0, s0
        LI      a5, 1
        ECALL

.data
.align
numbers:
        .tdouble 0.1
        .tdouble 0.2
        .tdouble 1
        .tdouble 0t1p-46
        .tdouble 0t1p-22
        .tdouble 0.3
        .tdouble inf
        .tdouble nan
        .tdouble -7.5
        .tdouble 10
        .tdouble 1e2300
        .tdouble 1e80
        .tdouble 0
        .tdouble 1e-2340
        .tdouble 1e-20
        .tdouble 2
        .tdouble -1
        .tdouble 3
        .tdouble -inf
small:  .tfloat 0.1, -0t1.T, -inf
result: .word   0, 0
.rodata
.align
expected:
        .word   762559748499, 1906070063831     ; FADD.D 0.1, 0.2
        .word   847288609443, 1906070063831     ; FADD.W 0.1, 0.2
        .word   0, 1906496226369                ; FADD.D 1, 0t1p-46
        .word   0, 1906496226369                ; FADD.W 1, 0t1p-22
        .word   3050238993995, 1905953837684    ; FSUB.D 0.3, 0.1
        .word   0, 0                            ; FSUB.D 1, 1
        .word   3812798742493, 3812798742493    ; FSUB.D inf, inf
        .word   3812798742493, 3812798742493    ; FADD.D 1, nan
        .word   1906399371247, -1906399371247   ; FMUL.D 0.1, -7.5
        .word   0, 1906496226369                ; FMUL.W 0.1, 10
        .word   -3812798742493, 3812411322005   ; FMUL.D 1e2300, 1e80
        .word   -3812798742493, 3812411322005   ; FMUL.W 1e80, 1e80
        .word   3812798742493, 3812798742493    ; FMUL.D 0, inf
        .word   807290205, 0                    ; FMUL.D 1e-2340, 1e-20
        .word   3812798742493, 1906302516124    ; FDIV.D 1, 2
        .word   -3812798742493, -1906302516124  ; FDIV.D -1, 2
        .word   0, 1906108805880                ; FDIV.W 1, 3
        .word   3050238993995, 1905953837684    ; FDIV.D 2, 10
        .word   -3812798742493, 3812411322005   ; FDIV.D 1, 0
        .word   3812798742493, -3812411322005   ; FDIV.D -1, 0
        .word   3812798742493, 3812798742493    ; FDIV.D 0, 0
        .word   0, 0                            ; FDIV.D 3, -inf
        .word   0, 1888674883875                ; FMA.D 0.1, 10, -1
        .word   2541865828329, 1906519471598    ; FMA.W 0.2, 0.3, 1
        .word   -876818008516, 1906656701190    ; FSQRT.D 2
        .word   -2824295364810, 1906719903693   ; FSQRT.W 3
        .word   3812798742493, 3812798742493    ; FSQRT.D -1
        .word   -3812798742493, 3812411322005   ; FSQRT.D inf
