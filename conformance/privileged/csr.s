; Conformance: CSRRW, CSRRS, CSRRC, field rules, views and counters
; (spec §7.2, §7.3, §7.6, §7.8, §7.9).
; expect: exit 0
;
; The program runs in M, where every CSR is accessible.

_start:
        CSRR    a0, mhartid
        LI      a1, 0
        CALL    check                   ; 1: a single hart is hart 0
        ; CSRRW returns the old value and writes the new one.
        LI      t0, 12345
        CSRRW   a0, mscratch, t0
        LI      a1, 0
        CALL    check                   ; 2: mscratch is 0 after reset
        CSRR    a0, mscratch
        LI      a1, 12345
        CALL    check                   ; 3
        ; CSRRS: trits where the mask is non-zero take the mask's trit.
        ; old = 0t1T0 (= 6), mask = 0tT01 (= −8): result 0tTT1 (= −11).
        LI      t0, 6
        CSRW    mscratch, t0
        LI      t0, -8
        CSRRS   a0, mscratch, t0
        LI      a1, 6
        CALL    check                   ; 4: rd gets the old value
        CSRR    a0, mscratch
        LI      a1, -11
        CALL    check                   ; 5
        ; CSRRC: trits where the mask is non-zero become 0.
        ; 0tTT1 (= −11) with mask 0tT01 (= −8): 0tT0 (= −3).
        CSRRC   a0, mscratch, t0
        LI      a1, -11
        CALL    check                   ; 6
        CSRR    a0, mscratch
        LI      a1, -3
        CALL    check                   ; 7
        ; CSRRW with rd = rs1 swaps.
        LI      t0, 7
        CSRW    mscratch, t0
        LI      a0, 9
        CSRRW   a0, mscratch, a0
        LI      a1, 7
        CALL    check                   ; 8
        CSRR    a0, mscratch
        LI      a1, 9
        CALL    check                   ; 9
        ; Field rules: a value a field cannot hold stores 0, and trits
        ; outside every field read 0. Every trit T: only SPP, MPP and FS keep
        ; T, giving 0tT00TT000000 (= −61965).
        LI      t0, -3812798742493
        CSRW    mstatus, t0
        CSRR    a0, mstatus
        LI      a1, -61965
        CALL    check                   ; 10
        ; SPP = 1 (= 729) is not a mode S can return to.
        LI      t0, 729
        CSRW    mstatus, t0
        CSRR    a0, mstatus
        LI      a1, 0
        CALL    check                   ; 11
        ; sstatus shows SIE but not MIE: mstatus = 0t11 (= 4).
        LI      t0, 4
        CSRW    mstatus, t0
        CSRR    a0, sstatus
        LI      a1, 1
        CALL    check                   ; 12
        CSRW    sstatus, zero
        CSRR    a0, mstatus
        LI      a1, 3
        CALL    check                   ; 13: clearing sstatus keeps MIE
        CSRW    mstatus, zero
        ; mtvec: mode T stores 0; the base keeps its trits.
        LI      t0, 19682
        CSRW    mtvec, t0
        CSRR    a0, mtvec
        LI      a1, 19683
        CALL    check                   ; 14
        LI      t0, 19684
        CSRW    mtvec, t0
        CSRR    a0, mtvec
        LI      a1, 19684
        CALL    check                   ; 15: mode 1, vectored
        CSRW    mtvec, zero
        ; mepc is always a multiple of 3.
        CSRW    mepc, t0
        CSRR    a0, mepc
        LI      a1, 19683
        CALL    check                   ; 16
        ; environment-call from M (trit 11, = 177147) cannot be delegated.
        LI      t0, 177147
        CSRW    medeleg, t0
        CSRR    a0, medeleg
        LI      a1, 0
        CALL    check                   ; 17
        ; Software writes only the S trits of mip: trits 1 … 6 (= 1092)
        ; leave trits 1, 3 and 5 (= 273).
        LI      t0, 1092
        CSRW    mip, t0
        CSRR    a0, mip
        LI      a1, 273
        CALL    check                   ; 18
        CSRW    mip, zero
        ; sie shows only delegated interrupts: the S timer (trit 3, = 27).
        CSRW    mie, t0
        LI      t1, 27
        CSRW    mideleg, t1
        CSRR    a0, sie
        LI      a1, 27
        CALL    check                   ; 19
        CSRW    mie, zero
        CSRW    mideleg, zero
        ; instret counts retired instructions; cycle advances with it.
        CSRR    t0, instret
        CSRR    t1, instret
        SUB     a0, t1, t0
        LI      a1, 1
        CALL    check                   ; 20
        CSRR    t0, cycle
        NOP
        CSRR    t1, cycle
        SUB     a0, t1, t0
        LI      a1, 2
        CALL    check                   ; 21
        ; CSRRC with rs1 = r0 only reads, so it may read a read-only CSR.
        CSRRC   a0, mhartid, zero
        LI      a1, 0
        CALL    check                   ; 22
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
