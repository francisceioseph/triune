; Conformance: taking traps, xRET, modes, delegation and the access
; rules of the privileged instructions (spec §7.1, §7.4, §7.5, §7.7, §7.8).
; expect: exit 0
;
; The M handler records mcause, mepc and mtval in s1, s2 and s3. After an
; ECALL from U or S it continues in M at the address in s4; after any
; other exception it returns past the instruction that raised it.

_start:
        LA      t0, mhandler
        CSRW    mtvec, t0
        ; EBREAK in M: cause 4, mepc the EBREAK, mtval 0.
brk:    EBREAK
        MV      a0, s1
        LI      a1, 4
        CALL    check                   ; 1
        MV      a0, s2
        LA      a1, brk
        CALL    check                   ; 2
        MV      a0, s3
        LI      a1, 0
        CALL    check                   ; 3
        ; The trap saved mode M in MPP (t7 = 1, = 2187) and MIE = 0 in MPIE;
        ; MRET then set MPIE to 1 (t4, = 81) and MPP to U (t7 = T, = −2187).
        CSRR    a0, mstatus
        LI      a1, -2106
        CALL    check                   ; 4
        ; A load from a misaligned address: cause 5, mtval the address.
        LW      a0, 1(zero)
        MV      a0, s1
        LI      a1, 5
        CALL    check                   ; 5
        MV      a0, s3
        LI      a1, 1
        CALL    check                   ; 6
        ; Writing a read-only CSR is illegal: cause 3, mtval the word.
bad:    CSRW    cycle, zero
        MV      a0, s1
        LI      a1, 3
        CALL    check                   ; 7
        MV      a0, s3
        LW      a1, bad(zero)
        CALL    check                   ; 8

        ; Enter U: MPP = U (it already is, after the MRET above).
        LA      s4, back_from_u
        LA      t0, user
        CSRW    mepc, t0
        MRET
back_from_u:
        ; The last trap was the ECALL from U: cause 9, MPP = U.
        MV      a0, s1
        LI      a1, 9
        CALL    check                   ; 9
        ; Every MRET since the first set MIE from MPIE = 1, so each trap
        ; from U saved MIE = 1 in MPIE: MPP = U and MPIE = 1 (= −2106).
        CSRR    a0, mstatus
        LI      a1, -2106
        CALL    check                   ; 10
        ; U recorded its own results in s5 … s9 (see user below).
        MV      a0, s5
        LI      a1, 3
        CALL    check                   ; 11: CSRR mstatus in U is illegal
        MV      a0, s6
        LI      a1, 3
        CALL    check                   ; 12: MRET in U is illegal
        MV      a0, s7
        LI      a1, 3
        CALL    check                   ; 13: SRET in U is illegal
        MV      a0, s8
        LI      a1, 3
        CALL    check                   ; 14: WFI in U is illegal
        MV      a0, s9
        LI      a1, 1
        CALL    check                   ; 15: U may read cycle, here non-zero

        ; Enter S: MPP = S (t7 = 0).
        LI      t0, 2187
        CSRC    mstatus, t0
        LA      s4, back_from_s
        LA      t0, supervisor
        CSRW    mepc, t0
        MRET
back_from_s:
        MV      a0, s1
        LI      a1, 10
        CALL    check                   ; 16: ECALL from S
        MV      a0, s5
        LI      a1, 3
        CALL    check                   ; 17: CSRR mstatus in S is illegal
        MV      a0, s6
        LI      a1, 3
        CALL    check                   ; 18: MRET in S is illegal
        MV      a0, s7
        LI      a1, 0
        CALL    check                   ; 19: S reads sscratch

        ; Delegate breakpoint (trit 4, = 81) and ECALL from U (trit 9,
        ; = 19683) to S, then run U again.
        LI      t0, 19764
        CSRW    medeleg, t0
        LA      t0, shandler
        CSRW    stvec, t0
        LI      t0, -2187
        CSRS    mstatus, t0             ; MPP = U
        LA      s4, back_from_delegated
        LA      t0, user2
        CSRW    mepc, t0
        MRET
back_from_delegated:
        ; U's ECALL went to S, whose handler made an ECALL from S to M.
        MV      a0, s1
        LI      a1, 10
        CALL    check                   ; 20
        MV      a0, s5
        LI      a1, 4
        CALL    check                   ; 21: scause of the EBREAK in U
        MV      a0, s6
        LA      a1, ubrk
        CALL    check                   ; 22: sepc of the EBREAK
        MV      a0, s7
        LI      a1, 9
        CALL    check                   ; 23: scause of the ECALL from U
        ; After the ECALL from U, SPP = U (t6 = T, = −729), SPIE = SIE = 0;
        ; the SRET before it set SPIE to 1 and SPP to U as well.
        MV      a0, s8
        LI      a1, -729
        CALL    check                   ; 24
        LI      a0, 0
        LI      a5, 1
        ECALL

; Code run in U.
user:   CSRR    t0, mstatus
        MV      s5, s1
        MRET
        MV      s6, s1
        SRET
        MV      s7, s1
        WFI
        MV      s8, s1
        CSRR    t0, cycle
        CMP     s9, t0, zero
        ECALL

; Code run in S.
supervisor:
        CSRR    t0, mstatus
        MV      s5, s1
        MRET
        MV      s6, s1
        CSRR    s7, sscratch
        ECALL

; Code run in U with delegation: both traps go to S.
user2:
ubrk:   EBREAK
        ECALL

; The S handler records scause and sepc of an EBREAK in s5 and s6 and
; returns past it. For an ECALL it records scause and sstatus in s7 and
; s8 and makes an ECALL from S to M.
shandler:
        CSRR    t0, scause
        LI      t1, 9
        BEQ     t0, t1, s_ecall
        MV      s5, t0
        CSRR    s6, sepc
        ADDI    t0, s6, 3
        CSRW    sepc, t0
        SRET
s_ecall:
        MV      s7, t0
        CSRR    s8, sstatus
        ECALL

; The M handler.
mhandler:
        CSRR    s1, mcause
        CSRR    s2, mepc
        CSRR    s3, mtval
        LI      t0, 9
        BEQ     s1, t0, m_return
        LI      t0, 10
        BEQ     s1, t0, m_return
        ADDI    t0, s2, 3
        CSRW    mepc, t0
        MRET
m_return:
        JALR    zero, s4, 0

; check: counts one check in s0 and exits with that count if a0 ≠ a1.
check:  ADDI    s0, s0, 1
        BNE     a0, a1, fail
        RET
fail:   MV      a0, s0
        LI      a5, 1
        ECALL
