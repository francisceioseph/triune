; Conformance: the state of extension "F" and its exceptions (spec §13.6, §13.7).
; expect: exit 0
;
; The handler records mcause, mepc and mtval in s1, s2 and s3, and returns past the
; instruction that raised the exception.

; a0 becomes trit t10 of a0, the field FS.
.macro AND_FS
        SHL     a0, a0, 16
        SHR     a0, a0, 26
.endm

_start:
        LA      t0, handler
        CSRW    mtvec, t0
        ; FS is 0: every instruction is illegal, one that writes nothing too.
off:    FCMP    a0, f1, f2
        MV      a0, s1
        LI      a1, 3
        CALL    check                   ; 1
        MV      a0, s2
        LA      a1, off
        CALL    check                   ; 2
        MV      a0, s3
        LA      t0, off
        LW      a1, 0(t0)
        CALL    check                   ; 3: mtval is the word
        LI      s1, 0
        FLW     f1, 1(zero)
        MV      a0, s1
        LI      a1, 3
        CALL    check                   ; 4: illegal comes before misaligned
        ; sstatus shows FS.
        LI      t0, -59049
        CSRS    sstatus, t0
        CSRR    a0, mstatus
        AND_FS
        LI      a1, -1
        CALL    check                   ; 5
        ; A write to f0 changes no register, and FS stays T.
        FMV     f0, f1
        CSRR    a0, sstatus
        AND_FS
        LI      a1, -1
        CALL    check                   ; 6
        ; A load that traps changes neither the register nor FS.
        LI      s1, 0
        FLD     f1, 1(zero)
        MV      a0, s1
        LI      a1, 5
        CALL    check                   ; 7: load-address-misaligned
        MV      a0, s3
        LI      a1, 1
        CALL    check                   ; 8
        CSRR    a0, sstatus
        AND_FS
        LI      a1, -1
        CALL    check                   ; 9
        WTOF.D  f1, a1
        CSRR    a0, sstatus
        AND_FS
        LI      a1, 1
        CALL    check                   ; 10: a write changes it
        FSW     f1, 1(zero)
        MV      a0, s1
        LI      a1, 7
        CALL    check                   ; 11: store-address-misaligned
        ; The last word of RAM: sp is the address after it. An F54 there has its high
        ; word outside, and nothing of it is stored.
        LI      t0, 77
        SW      t0, -3(sp)
        FSD     f1, -3(sp)
        MV      a0, s1
        LI      a1, 8
        CALL    check                   ; 12: store-access-fault
        MV      a0, s3
        MV      a1, sp
        CALL    check                   ; 13: at the high word
        LW      a0, -3(sp)
        LI      a1, 77
        CALL    check                   ; 14
        FLD     f1, -3(sp)
        MV      a0, s1
        LI      a1, 6
        CALL    check                   ; 15: load-access-fault
        FTOW    a0, f1
        LI      a1, -1
        CALL    check                   ; 16: f1 is as it was
        ; A division by 0 is no exception.
        LI      s1, 0
        FDIV.D  f2, f1, f0
        MV      a0, s1
        LI      a1, 0
        CALL    check                   ; 17
        LI      a0, 0
        LI      a5, 1
        ECALL

handler:
        CSRR    s1, mcause
        CSRR    s2, mepc
        CSRR    s3, mtval
        ADDI    t2, s2, 3
        CSRW    mepc, t2
        MRET

; check: counts one check in s0 and exits with that count if a0 ≠ a1.
check:  ADDI    s0, s0, 1
        BNE     a0, a1, fail
        RET
fail:   MV      a0, s0
        LI      a5, 1
        ECALL
