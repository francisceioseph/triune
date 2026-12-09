; Conformance: the firmware services and the state in which the firmware
; starts the kernel (spec §9.10). It runs as a kernel, linked at 0h2000,
; on firmware/firmware.s, with RAM of 2 × 3⁹ trytes. The console's input
; is "x".
; expect: exit 0
; output: ok\n
;
; The S handler records scause in s1. After an ECALL from U it returns to
; S at s4. After the S timer interrupt it calls set_timer with the largest
; word. After any other exception it returns past the instruction. It
; saves the registers it changes on the stack.

        .equ    EXIT, 1
        .equ    PUTCHAR, 4
        .equ    GETCHAR, 5
        .equ    SET_TIMER, 6
        .equ    TIME, 7
        .equ    MAX, 3812798742493

_start:
        ; The entry state, before anything changes it.
        MV      s5, a0
        MV      s6, a1
        MV      s7, a2
        MV      sp, a2
        LA      t0, shandler
        CSRW    stvec, t0
        MV      a0, s5
        LI      a1, 0
        CALL    check                   ; 1: a0 = hart 0
        MV      a0, s6
        LI      a1, 39366
        CALL    check                   ; 2: a1 = the kernel region
        MV      a0, s7
        LI      a1, 59049
        CALL    check                   ; 3: a2 = 3⁹ + 2 × 3⁹, the end of RAM
        CSRR    a0, sstatus
        LI      a1, 0
        CALL    check                   ; 4
        CSRR    a0, sie
        LI      a1, 0
        CALL    check                   ; 5
        CSRR    a0, satp
        LI      a1, 0
        CALL    check                   ; 6
        ; putchar.
        LI      a0, 111
        LI      a5, PUTCHAR
        ECALL
        LI      a1, 0
        CALL    check                   ; 7: "o"
        LI      a0, 107
        LI      a5, PUTCHAR
        ECALL
        LI      a0, 10
        LI      a5, PUTCHAR
        ECALL
        LI      a0, 256
        LI      a5, PUTCHAR
        ECALL
        LI      a1, -22
        CALL    check                   ; 8: not an octet
        LI      a0, -1
        LI      a5, PUTCHAR
        ECALL
        LI      a1, -22
        CALL    check                   ; 9: not an octet either
        ; getchar consumes.
        LI      a5, GETCHAR
        ECALL
        LI      a1, 120
        CALL    check                   ; 10: "x"
        LI      a5, GETCHAR
        ECALL
        LI      a1, -1
        CALL    check                   ; 11: end of input
        ; Unknown services.
        LI      a5, 2
        ECALL
        LI      a1, -38
        CALL    check                   ; 12: write is not a firmware service
        LI      a5, 99
        ECALL
        LI      a1, -38
        CALL    check                   ; 13
        ; A service changes a0 and nothing else.
        LI      t0, 101
        LI      t1, 102
        LI      t2, 103
        LI      a1, 104
        LI      a4, 105
        LI      a5, TIME
        ECALL
        MV      s2, a0
        ADD     a0, t0, t1
        ADD     a0, a0, t2
        ADD     a0, a0, a1
        ADD     a0, a0, a4
        LI      a1, 515
        CALL    check                   ; 14: 101 + … + 105
        MV      a0, a5
        LI      a1, 7
        CALL    check                   ; 15: a5 is kept too
        ; time grows.
        LI      a5, TIME
        ECALL
        SUB     a0, a0, s2
        CMP     a0, a0, zero
        LI      a1, 1
        CALL    check                   ; 16
        ; Exceptions in S are delegated to S.
        LI      s1, 0
        EBREAK
        MV      a0, s1
        LI      a1, 4
        CALL    check                   ; 17: breakpoint
        ; So is an ECALL from U.
        LI      t0, -729
        CSRS    sstatus, t0             ; SPP = U
        LA      t0, user
        CSRW    sepc, t0
        LA      s4, back_from_u
        SRET
back_from_u:
        MV      a0, s1
        LI      a1, 9
        CALL    check                   ; 18: environment-call from U
        ; A timer in the past makes the S timer interrupt pending; with SIE
        ; = 0 it is not taken. (The SRET into U set SIE from SPIE = 1, and
        ; the SRET back kept it: clear it first.)
        LI      t0, 1
        CSRC    sstatus, t0
        LI      a0, 0
        LI      a5, SET_TIMER
        ECALL
        LI      a1, 0
        CALL    check                   ; 19: set_timer returns 0
        LI      t0, 27
        CSRS    sie, t0                 ; STIE
        NOP
        CSRR    a0, sip
        LI      a1, 27
        CALL    check                   ; 20: pending, trit 3
        LI      a0, MAX
        LI      a5, SET_TIMER
        ECALL
        CSRR    a0, sip
        LI      a1, 0
        CALL    check                   ; 21: set_timer clears it
        ; Now take it: SIE = 1, and a deadline a little ahead.
        LI      s1, 0
        LI      t0, 1
        CSRS    sstatus, t0             ; SIE
        LI      a5, TIME
        ECALL
        ADDI    a0, a0, 20
        LI      a5, SET_TIMER
        ECALL
wait:   BEQ     s1, zero, wait
        MV      a0, s1
        LI      a1, -3
        CALL    check                   ; 22: scause of the S timer
        CSRR    a0, sip
        LI      a1, 0
        CALL    check                   ; 23: the handler cleared it
        LI      a0, 0
        LI      a5, EXIT
        ECALL

; Code run in U.
user:   ECALL

; The S handler.
shandler:
        ADDI    sp, sp, -9
        SW      a0, 0(sp)
        SW      a5, 3(sp)
        SW      t0, 6(sp)
        CSRR    s1, scause
        LI      t0, 9
        BEQ     s1, t0, s_from_u
        LI      t0, -3
        BEQ     s1, t0, s_timer
        CSRR    t0, sepc
        ADDI    t0, t0, 3
        CSRW    sepc, t0
        J       s_return
s_timer:
        LI      a0, MAX
        LI      a5, SET_TIMER
        ECALL
        J       s_return
s_from_u:
        CSRW    sepc, s4
        LI      t0, -729
        CSRC    sstatus, t0             ; SPP = S
s_return:
        LW      a0, 0(sp)
        LW      a5, 3(sp)
        LW      t0, 6(sp)
        ADDI    sp, sp, 9
        SRET

; check: counts one check in s0 and exits with that count if a0 ≠ a1.
check:  ADDI    s0, s0, 1
        BNE     a0, a1, fail
        RET
fail:   MV      a0, s0
        LI      a5, EXIT
        ECALL
