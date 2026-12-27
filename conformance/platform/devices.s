; Conformance: the devices of the full platform (spec §9.7, §9.8).
; It runs as firmware, in M, with no kernel. The console's input is "AB".
; expect: exit 0
; output: ok\n
;
; The M handler records mcause and mtval in s1 and s3. After the M timer
; interrupt it writes the largest word to TIMECMP; after an
; instruction-access-fault it returns to ra; after any other exception it
; returns past the instruction. A failed check writes its number to EXIT.

        .equ    CONSOLE, -2187
        .equ    TIMER, -4374
        .equ    POWER, -6561
        .equ    NETWORK, -19683
        .equ    MAX, 3812798742493

_start:
        LA      t0, mhandler
        CSRW    mtvec, t0
        LI      a2, TIMER
        LI      a3, CONSOLE
        LI      a4, POWER
        ; TIME counts instructions: two reads in a row differ by 1.
        LW      t0, 0(a2)
        LW      t1, 0(a2)
        SUB     a0, t1, t0
        LI      a1, 1
        CALL    check                   ; 1
        LW      a0, 3(a2)
        LI      a1, MAX
        CALL    check                   ; 2: TIMECMP at reset
        LI      t0, 12345
        SW      t0, 3(a2)
        LW      a0, 3(a2)
        LI      a1, 12345
        CALL    check                   ; 3: TIMECMP reads back
        ; Writes to TIME are ignored.
        LW      t0, 0(a2)
        SW      zero, 0(a2)
        LW      t1, 0(a2)
        SUB     a0, t1, t0
        LI      a1, 2
        CALL    check                   ; 4
        ; The M timer interrupt is pending exactly when TIME ≥ TIMECMP.
        SW      zero, 3(a2)
        CSRR    a0, mip
        LI      a1, 81
        CALL    check                   ; 5: mip trit 4
        LI      t0, MAX
        SW      t0, 3(a2)
        CSRR    a0, mip
        LI      a1, 0
        CALL    check                   ; 6: cleared by a later TIMECMP
        ; Take the M timer interrupt.
        LI      t0, 81
        CSRW    mie, t0
        LI      t0, 3
        CSRS    mstatus, t0             ; MIE (t1)
        LW      t0, 0(a2)
        ADDI    t0, t0, 10
        SW      t0, 3(a2)
        LI      s1, 0
wait:   BEQ     s1, zero, wait
        MV      a0, s1
        LI      a1, -4
        CALL    check                   ; 7: mcause of the M timer
        CSRW    mie, zero
        ; RX shows the next octet without consuming it; a write consumes it.
        LW      a0, 3(a3)
        LI      a1, 65
        CALL    check                   ; 8: "A"
        LW      a0, 3(a3)
        LI      a1, 65
        CALL    check                   ; 9: still "A"
        SW      zero, 3(a3)
        LW      a0, 3(a3)
        LI      a1, 66
        CALL    check                   ; 10: "B"
        SW      zero, 3(a3)
        LW      a0, 3(a3)
        LI      a1, -1
        CALL    check                   ; 11: end of input
        SW      zero, 3(a3)
        LW      a0, 3(a3)
        LI      a1, -1
        CALL    check                   ; 12: and it stays there
        ; TX sends octets and ignores other values; it reads 0.
        LI      t0, 111
        SW      t0, 0(a3)
        LI      t0, 256
        SW      t0, 0(a3)
        LI      t0, 107
        SW      t0, 0(a3)
        LI      t0, -5
        SW      t0, 0(a3)
        LI      t0, 10
        SW      t0, 0(a3)
        LW      a0, 0(a3)
        LI      a1, 0
        CALL    check                   ; 13
        LW      a0, 0(a4)
        LI      a1, 0
        CALL    check                   ; 14: EXIT reads 0
        ; Device registers are words: a tryte access faults.
        LT      t0, 0(a3)
        MV      a0, s1
        LI      a1, 6
        CALL    check                   ; 15: load-access-fault
        MV      a0, s3
        MV      a1, a3
        CALL    check                   ; 16: mtval is the address
        LI      t0, 1
        ST      t0, 0(a3)
        MV      a0, s1
        LI      a1, 8
        CALL    check                   ; 17: store-access-fault
        ; An address in a device page that holds no register.
        LW      t0, 12(a3)
        MV      a0, s1
        LI      a1, 6
        CALL    check                   ; 18
        SW      t0, 3(a4)
        MV      a0, s1
        LI      a1, 8
        CALL    check                   ; 19
        ; Devices cannot hold instructions.
        JALR    ra, a3, 0
        MV      a0, s1
        LI      a1, 2
        CALL    check                   ; 20: instruction-access-fault
        ; Address 0 is still not backed.
        LW      t0, 0(zero)
        MV      a0, s1
        LI      a1, 6
        CALL    check                   ; 21
        ; A network card without a cable: LINK is 0, its addresses read back,
        ; and nothing comes, not even what it sends.
        LI      a3, NETWORK
        LW      a0, 3(a3)
        LI      a1, 0
        CALL    check                   ; 22: LINK
        LA      t0, _start
        SW      t0, 6(a3)
        SW      t0, 12(a3)
        LW      a0, 6(a3)
        MV      a1, t0
        CALL    check                   ; 23: SEND_ADDRESS
        LW      a0, 12(a3)
        CALL    check                   ; 24: RECEIVE_ADDRESS
        LI      t0, 14
        SW      t0, 9(a3)
        LI      t0, 1
        SW      t0, 15(a3)
        LW      a0, 9(a3)
        LI      a1, 0
        CALL    check                   ; 25: SEND reads 0
        LW      a0, 15(a3)
        CALL    check                   ; 26: RECEIVED
        LI      t0, 0
        SW      t0, 0(a4)               ; EXIT 0

; The M handler.
mhandler:
        CSRR    s1, mcause
        CSRR    s3, mtval
        LI      gp, -4
        BEQ     s1, gp, m_timer
        LI      gp, 2
        BEQ     s1, gp, m_fetch
        CSRR    gp, mepc
        ADDI    gp, gp, 3
        CSRW    mepc, gp
        MRET
m_timer:
        LI      gp, MAX
        SW      gp, 3(a2)
        MRET
m_fetch:
        CSRW    mepc, ra
        MRET

; check: counts one check in s0 and writes its number to EXIT if a0 ≠ a1.
check:  ADDI    s0, s0, 1
        BNE     a0, a1, fail
        RET
fail:   LI      t0, POWER
        SW      s0, 0(t0)
