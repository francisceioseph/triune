; Conformance: the interrupt controller and the console's interrupt
; (spec §7.6, §9.8). It runs as a kernel, linked at 0h2000, on
; firmware/firmware.s, with no disk. The console's input is "ab".
; expect: exit 0
; output: ok\n
;
; The S handler counts S external interrupts in s2, records scause in s1
; and writes 0 to ENABLE, since a level-triggered source stays pending
; until its device changes. After an exception it returns past the
; instruction.

        .equ    EXIT, 1
        .equ    PUTCHAR, 4
        .equ    CONSOLE, -2187
        .equ    INTC, -8748
        .equ    DISK, -10935
        .equ    SEIP, 243               ; trit 5, 0t100000

_start:
        MV      sp, a2
        LA      t0, shandler
        CSRW    stvec, t0
        LI      a3, INTC
        LI      a4, CONSOLE
        LI      s3, DISK
        ; Input has arrived, so source 1 is pending; the disk is idle.
        LW      a0, 0(a3)
        LI      a1, 3
        CALL    check                   ; 1: PENDING = 0t10 (= 3)
        LW      a0, 3(a3)
        LI      a1, 0
        CALL    check                   ; 2: ENABLE is 0 at reset
        CSRR    a0, sip
        LI      a1, 0
        CALL    check                   ; 3: nothing enabled, no S external
        ; ENABLE keeps only the trits of sources 1 to 5: 0t1111111
        ; (= 1093) reads 0t111110.
        LI      t0, 1093
        SW      t0, 3(a3)
        LW      a0, 3(a3)
        LI      a1, 363
        CALL    check                   ; 4: ENABLE = 0t111110 (= 363)
        CSRR    a0, sip
        LI      a1, SEIP
        CALL    check                   ; 5: S external pending
        ; Not taken while sie and SIE are 0.
        LI      t0, SEIP
        CSRS    sie, t0
        NOP
        MV      a0, s2
        LI      a1, 0
        CALL    check                   ; 6: SIE is 0, not taken
        LI      t0, 1
        CSRS    sstatus, t0
        NOP
        MV      a0, s2
        LI      a1, 1
        CALL    check                   ; 7: taken once SIE is 1
        MV      a0, s1
        LI      a1, -5
        CALL    check                   ; 8: scause = −5, S external
        CSRR    a0, sip
        LI      a1, 0
        CALL    check                   ; 9: the handler disabled the source
        LW      a0, 0(a3)
        LI      a1, 3
        CALL    check                   ; 10: still pending at the device
        ; Consuming the input changes the source only at the end of input,
        ; which is pending too.
        LW      a0, 3(a4)
        LI      a1, 97
        CALL    check                   ; 11: RX = "a"
        SW      zero, 3(a4)
        LW      a0, 3(a4)
        LI      a1, 98
        CALL    check                   ; 12: RX = "b"
        SW      zero, 3(a4)
        LW      a0, 3(a4)
        LI      a1, -1
        CALL    check                   ; 13: RX = −1, the end
        LW      a0, 0(a3)
        LI      a1, 3
        CALL    check                   ; 14: the end of input is pending
        ; The disk: with no disk every command fails, and STATUS = −1 is
        ; pending as source 2.
        LI      t0, 1
        SW      t0, 6(s3)
        LW      a0, 9(s3)
        LI      a1, -1
        CALL    check                   ; 15: the command failed
        LW      a0, 0(a3)
        LI      a1, 12
        CALL    check                   ; 16: PENDING = 0t110 (= 12)
        ; Enabling only the disk takes the interrupt at once.
        LI      t0, 9
        SW      t0, 3(a3)
        NOP
        MV      a0, s2
        LI      a1, 2
        CALL    check                   ; 17: a second interrupt
        ; Writing STATUS clears source 2; with the disk enabled again,
        ; nothing is taken.
        SW      zero, 9(s3)
        LW      a0, 0(a3)
        LI      a1, 3
        CALL    check                   ; 18: PENDING = 0t10 (= 3)
        LI      t0, 9
        SW      t0, 3(a3)
        NOP
        MV      a0, s2
        LI      a1, 2
        CALL    check                   ; 19: no third interrupt
        ; Device registers are words: a tryte load faults.
        LT      t0, 0(a3)
        MV      a0, s1
        LI      a1, 6
        CALL    check                   ; 20: load-access-fault
        ; An address of the page that holds no register faults too: the first
        ; after CALL of hart 8.
        LW      t0, 36(a3)
        MV      a0, s1
        LI      a1, 6
        CALL    check                   ; 21: load-access-fault
        LI      a0, 111
        LI      a5, PUTCHAR
        ECALL
        LI      a0, 107
        ECALL
        LI      a0, 10
        ECALL
        LI      a0, 0
        LI      a5, EXIT
        ECALL

shandler:
        ADDI    sp, sp, -3
        SW      t0, 0(sp)
        CSRR    s1, scause
        LI      t0, -5
        BEQ     s1, t0, s_external
        CSRR    t0, sepc
        ADDI    t0, t0, 3
        CSRW    sepc, t0
        J       s_return
s_external:
        ADDI    s2, s2, 1
        SW      zero, 3(a3)
s_return:
        LW      t0, 0(sp)
        ADDI    sp, sp, 3
        SRET

check:  ADDI    s0, s0, 1
        BNE     a0, a1, fail
        RET
fail:   MV      a0, s0
        LI      a5, EXIT
        ECALL
