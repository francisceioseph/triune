; Conformance: interrupts raised by software, enables, priority, the
; vectored mode of xtvec, delegation and WFI (spec §7.3, §7.6, §7.7, §7.8).
; expect: exit 0
;
; Only the S interrupts can be raised by software (spec §7.6); while they
; are not delegated, they go to M like any other interrupt.
;
; The M handler records mcause and mepc in s1 and s2. For an interrupt it
; also shifts the previous cause into s6, keeps the new one in s5, clears
; the interrupt's pending trit and returns. For an ECALL from S it
; continues in M at the address in s4.

        .equ    SSI, 3                  ; trit 1: S software
        .equ    STI, 27                 ; trit 3: S timer
        .equ    MIE, 3                  ; mstatus trit 1

_start:
        LA      t0, mhandler
        CSRW    mtvec, t0
        LI      t0, SSI
        CSRW    mie, t0
        CSRS    mip, t0
        ; Pending and enabled, but MIE = 0 in M: not taken.
        NOP
        MV      a0, s1
        LI      a1, 0
        CALL    check                   ; 1
        ; WFI returns when an interrupt is ready, taken or not.
        WFI
        ; Setting MIE makes it taken before the next instruction.
        LI      t0, MIE
        CSRS    mstatus, t0
after_enable:
        MV      a0, s1
        LI      a1, -1
        CALL    check                   ; 2: S software, not delegated
        MV      a0, s2
        LA      a1, after_enable
        CALL    check                   ; 3: mepc is the next instruction
        CSRR    a0, mip
        LI      a1, 0
        CALL    check                   ; 4: the handler cleared it

        ; Priority: S software (1) comes before S timer (3).
        LI      t0, 30
        CSRW    mie, t0
        CSRW    mip, t0                 ; both pending at once
        NOP
        MV      a0, s6
        LI      a1, -1
        CALL    check                   ; 5: taken first
        MV      a0, s5
        LI      a1, -3
        CALL    check                   ; 6: taken second

        ; Vectored mode: interrupt n goes to the base + 3n.
        LA      t0, vtable
        ADDI    t0, t0, 1
        CSRW    mtvec, t0
        LI      t0, SSI
        CSRS    mip, t0
        NOP
        MV      a0, s8
        LI      a1, 1
        CALL    check                   ; 7: through entry 1 of the table
        LA      t0, mhandler
        CSRW    mtvec, t0

        ; Delegated to S, the interrupt is never taken in M ...
        LI      t0, SSI
        CSRW    mideleg, t0
        CSRW    mie, t0
        LI      s1, 0
        CSRS    mip, t0
        NOP
        MV      a0, s1
        LI      a1, 0
        CALL    check                   ; 8
        ; ... but is taken as soon as the hart is in U, even with SIE = 0.
        LA      t0, shandler
        CSRW    stvec, t0
        LI      t0, -2187
        CSRS    mstatus, t0             ; MPP = U
        LA      t0, user
        CSRW    mepc, t0
        LA      s4, back
        MRET
back:
        MV      a0, s7
        LI      a1, -1
        CALL    check                   ; 9: scause
        MV      a0, s9
        LA      a1, user
        CALL    check                   ; 10: sepc, the first instruction of U
        MV      a0, s1
        LI      a1, 10
        CALL    check                   ; 11: then an ECALL from S
        CSRR    a0, mip
        LI      a1, 0
        CALL    check                   ; 12: S cleared sip
        LI      a0, 0
        LI      a5, 1
        ECALL

; Never runs: the interrupt arrives first.
user:   J       fail

; The S handler records scause and sepc in s7 and s9, clears the pending
; trit through sip, and calls M.
shandler:
        CSRR    s7, scause
        CSRR    s9, sepc
        LI      t0, SSI
        CSRC    sip, t0
        ECALL

; The vector table: exceptions at the base, interrupt n at base + 3n.
vtable: J       mhandler
        J       vec1
vec1:   LI      s8, 1
        J       mhandler

mhandler:
        CSRR    s1, mcause
        CSRR    s2, mepc
        B3      s1, zero, m_interrupt, fail, m_exception
m_interrupt:
        MV      s6, s5
        MV      s5, s1
        NEG     t1, s1                  ; n
        LI      t0, 1
        SH      t0, t0, t1              ; 3ⁿ
        CSRC    mip, t0
        MRET
m_exception:
        LI      t0, 10
        BNE     s1, t0, fail
        JALR    zero, s4, 0

; check: counts one check in s0 and exits with that count if a0 ≠ a1.
check:  ADDI    s0, s0, 1
        BNE     a0, a1, fail
        RET
fail:   MV      a0, s0
        LI      a5, 1
        ECALL
